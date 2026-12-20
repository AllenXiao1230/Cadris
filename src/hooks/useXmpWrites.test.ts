// @vitest-environment jsdom
import { act, renderHook, waitFor } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import { useXmpWrites } from "./useXmpWrites";

const backend = vi.hoisted(() => ({
  syncXmpSidecars: vi.fn(),
  handoffStatus: vi.fn(),
}));
vi.mock("../lib/tauriApi", () => ({ tauriApi: backend }));

test("reopens a failed paired sidecar on a different mount without writing until confirmation", async () => {
  const pair = ["day/1.ARW", "day/1.JPG"];
  const notify = vi.fn(), report = vi.fn();
  backend.handoffStatus.mockResolvedValue({ xmp: [] });
  backend.syncXmpSidecars.mockResolvedValueOnce({ written: 0, skipped: 0, failed: ["唯讀"], retryPaths: pair });
  const first = renderHook(() => useXmpWrites("D:/cards", false, notify, report));
  await act(async () => { first.result.current.queueXmp(pair); await first.result.current.flushXmp(); });
  expect(first.result.current.lastFailure).not.toBeNull();
  first.unmount();
  backend.handoffStatus.mockResolvedValue({ xmp: [{ sidecar: "day/1.xmp", paths: pair, error: "唯讀" }] });
  const next = renderHook(() => useXmpWrites("/Volumes/cards", false, notify, report));
  await waitFor(() => expect(next.result.current.lastFailure).not.toBeNull());
  expect(backend.syncXmpSidecars).toHaveBeenCalledTimes(1);
  backend.syncXmpSidecars.mockResolvedValueOnce({ written: 1, skipped: 0, failed: [] });
  await act(async () => { await next.result.current.lastFailure!.execute!(); });
  expect(backend.syncXmpSidecars).toHaveBeenLastCalledWith("/Volumes/cards", pair, false);
  expect(next.result.current.lastFailure).toBeNull();
  next.unmount();
});

test("a delayed response from a previous library cannot publish a retry in the next one",async()=>{
  const notify = vi.fn(), report = vi.fn();
  backend.handoffStatus.mockResolvedValue({xmp:[]});
  let finish!:()=>void;
  backend.syncXmpSidecars.mockImplementationOnce(()=>new Promise(resolve=>{
    finish=()=>resolve({failed:["late"],retryPaths:["same.jpg"],written:0,skipped:0});
  }));
  const hook=renderHook((root:string)=>useXmpWrites(root,false,notify,report),{initialProps:"first"});
  let result!:Promise<void>;
  await act(async()=>{result=hook.result.current.syncInplaceXmp(["same.jpg"]);});
  hook.rerender("second");
  await act(async()=>{finish();await result;});
  expect(hook.result.current.lastFailure).toBeNull();
  expect(hook.result.current.pendingCount()).toBe(0);
  expect(report).not.toHaveBeenCalled();
  hook.unmount();
});

test("a successful narrow retry preserves an unresolved whole-library inventory",async()=>{
  const report=vi.fn();
  backend.handoffStatus.mockResolvedValue({xmp:[],bulk:"清單未建立"});
  const hook=renderHook(()=>useXmpWrites("root",false,vi.fn(),report));
  await waitFor(()=>expect(hook.result.current.lastFailure).not.toBeNull());
  backend.syncXmpSidecars.mockResolvedValueOnce({failed:[],written:1,skipped:0});
  await act(async()=>{await hook.result.current.syncInplaceXmp(["one.jpg"]);});
  expect(hook.result.current.pendingCount()).toBe(Infinity);
  expect(hook.result.current.lastFailure?.action).toBe("重新同步");
  hook.unmount();
});
