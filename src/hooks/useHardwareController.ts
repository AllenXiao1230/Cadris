import { listen } from "@tauri-apps/api/event";
import { useCallback, useEffect, useRef, useState } from "react";
import { resolveHardwareAction } from "../lib/hardwareController";
import { tauriApi } from "../lib/tauriApi";
import type { HardwareAction, HardwareBindings, MidiInputEvent, MidiPortInfo } from "../types/photo";

type UseHardwareControllerParams = {
  enabled: boolean;
  bindings: HardwareBindings;
  suppressed: boolean;
  onAction: (action: HardwareAction) => void;
  onAnalogPan?: (dx: number, dy: number) => void;
  recordingAction: HardwareAction | null;
  onCaptureBinding: (action: HardwareAction, inputKey: string) => void;
  showToast: (message: string) => void;
};

const REPEAT_ACTIONS = new Set<HardwareAction>(["previous", "next"]);
const INITIAL_REPEAT_DELAY_MS = 380;
const REPEAT_INTERVAL_MS = 115;

export function useHardwareController({
  enabled,
  bindings,
  suppressed,
  onAction,
  onAnalogPan,
  recordingAction,
  onCaptureBinding,
  showToast,
}: UseHardwareControllerParams) {
  const [connectedGamepads, setConnectedGamepads] = useState<string[]>([]);
  const [midiPorts, setMidiPorts] = useState<MidiPortInfo[]>([]);
  const [connectedMidiPort, setConnectedMidiPort] = useState<string | null>(null);
  const [lastHardwareInput, setLastHardwareInput] = useState<string | null>(null);

  const bindingsRef = useRef(bindings);
  bindingsRef.current = bindings;
  const suppressedRef = useRef(suppressed);
  suppressedRef.current = suppressed;
  const onActionRef = useRef(onAction);
  onActionRef.current = onAction;
  const onAnalogPanRef = useRef(onAnalogPan);
  onAnalogPanRef.current = onAnalogPan;
  const recordingRef = useRef(recordingAction);
  recordingRef.current = recordingAction;
  const onCaptureRef = useRef(onCaptureBinding);
  onCaptureRef.current = onCaptureBinding;

  const refreshMidiPorts = useCallback(async () => {
    try {
      const [ports, activePort] = await Promise.all([
        tauriApi.listMidiPorts(),
        tauriApi.connectedMidiPort(),
      ]);
      setMidiPorts(Array.isArray(ports) ? ports : []);
      setConnectedMidiPort(typeof activePort === "string" ? activePort : null);
    } catch {
      setMidiPorts([]);
      setConnectedMidiPort(null);
    }
  }, []);

  const connectMidiPort = useCallback(
    async (portName: string) => {
      try {
        const connected = await tauriApi.connectMidiPort(portName);
        setConnectedMidiPort(connected);
        showToast(`已連線 MIDI 控制器：${connected}`);
      } catch (error) {
        showToast(`MIDI 連線失敗：${String(error)}`);
      }
    },
    [showToast],
  );

  const disconnectMidiPort = useCallback(async () => {
    try {
      await tauriApi.disconnectMidiPort();
      setConnectedMidiPort(null);
      showToast("已中斷 MIDI 控制器連線");
    } catch (error) {
      showToast(`中斷 MIDI 失敗：${String(error)}`);
    }
  }, [showToast]);

  const dispatchInputKey = useCallback((inputKey: string) => {
    setLastHardwareInput(inputKey);
    if (recordingRef.current) {
      onCaptureRef.current(recordingRef.current, inputKey);
      return;
    }
    if (suppressedRef.current) return;
    const action = resolveHardwareAction(inputKey, bindingsRef.current);
    if (action) {
      onActionRef.current(action);
    }
  }, []);

  // Refresh MIDI ports once on mount.
  useEffect(() => {
    void refreshMidiPorts();
  }, [refreshMidiPorts]);

  // Listen to native Rust midir events (CoreMIDI on macOS, WinMM on Windows).
  useEffect(() => {
    if (!enabled && !recordingAction) return;
    let active = true;
    let unlisten: (() => void) | undefined;
    listen<MidiInputEvent>("cadris://midi-input", (event) => {
      if (!active) return;
      dispatchInputKey(event.payload.key);
    }).then((fn) => {
      if (active) unlisten = fn;
      else fn();
    });
    return () => {
      active = false;
      unlisten?.();
    };
  }, [dispatchInputKey, enabled, recordingAction]);

  // Track Web Gamepad API connect/disconnect events + lightweight polling only when a gamepad is attached.
  useEffect(() => {
    if (typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") {
      return;
    }
    const syncGamepadList = () => {
      const pads = Array.from(navigator.getGamepads() ?? []).filter(
        (pad): pad is Gamepad => Boolean(pad && pad.connected),
      );
      setConnectedGamepads(pads.map((pad) => pad.id));
      return pads.length > 0;
    };

    syncGamepadList();
    const onConnected = (event: GamepadEvent) => {
      syncGamepadList();
      showToast(`已偵測到手把控制器：${event.gamepad.id.slice(0, 42)}`);
    };
    const onDisconnected = () => {
      syncGamepadList();
    };
    window.addEventListener("gamepadconnected", onConnected);
    window.addEventListener("gamepaddisconnected", onDisconnected);
    return () => {
      window.removeEventListener("gamepadconnected", onConnected);
      window.removeEventListener("gamepaddisconnected", onDisconnected);
    };
  }, [showToast]);

  useEffect(() => {
    if ((!enabled && !recordingAction) || connectedGamepads.length === 0) return;
    if (typeof navigator === "undefined" || typeof navigator.getGamepads !== "function") return;

    let rafId = 0;
    const pressedSince = new Map<string, number>();
    const lastFired = new Map<string, number>();

    const poll = () => {
      const now = performance.now();
      const pads = navigator.getGamepads();
      for (const pad of pads) {
        if (!pad || !pad.connected) continue;
        pad.buttons.forEach((button, index) => {
          const key = `gp:btn:${index}`;
          const isPressed = button.pressed || button.value > 0.55;
          if (isPressed) {
            const firstAt = pressedSince.get(key);
            if (firstAt === undefined) {
              pressedSince.set(key, now);
              lastFired.set(key, now);
              dispatchInputKey(key);
            } else if (!recordingRef.current) {
              const action = resolveHardwareAction(key, bindingsRef.current);
              if (
                action
                && REPEAT_ACTIONS.has(action)
                && now - firstAt >= INITIAL_REPEAT_DELAY_MS
                && now - (lastFired.get(key) ?? 0) >= REPEAT_INTERVAL_MS
              ) {
                lastFired.set(key, now);
                dispatchInputKey(key);
              }
            }
          } else if (pressedSince.has(key)) {
            pressedSince.delete(key);
            lastFired.delete(key);
          }
        });

        // Left analog stick pans zoomed 1:1 view smoothly when not recording or suppressed.
        if (!recordingRef.current && !suppressedRef.current && onAnalogPanRef.current && pad.axes.length >= 2) {
          const ax = Math.abs(pad.axes[0]) > 0.22 ? pad.axes[0] : 0;
          const ay = Math.abs(pad.axes[1]) > 0.22 ? pad.axes[1] : 0;
          if (ax !== 0 || ay !== 0) {
            onAnalogPanRef.current(-ax * 16, -ay * 16);
          }
        }
      }
      rafId = window.requestAnimationFrame(poll);
    };

    rafId = window.requestAnimationFrame(poll);
    return () => {
      window.cancelAnimationFrame(rafId);
    };
  }, [connectedGamepads.length, dispatchInputKey, enabled, recordingAction]);

  return {
    connectedGamepads,
    midiPorts,
    connectedMidiPort,
    lastHardwareInput,
    refreshMidiPorts,
    connectMidiPort,
    disconnectMidiPort,
  };
}
