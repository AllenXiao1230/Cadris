import type { AiAnalysisProgress } from "../../types/photo";

type AiAnalysisBarProps = {
  progress: AiAnalysisProgress;
};

const engineLabel = (engine: string) => {
  if (engine === "onnx-coreml") return "ONNX · CoreML";
  if (engine === "onnx-directml") return "ONNX · DirectML";
  if (engine === "onnx-cpu") return "ONNX · CPU";
  return "本機視覺引擎";
};

export function AiAnalysisBar({ progress }: AiAnalysisBarProps) {
  const clamped = Math.min(progress.processed, progress.total);
  const percent = progress.total ? Math.round((clamped / progress.total) * 100) : 0;

  return (
    <section
      className="warmup-progress-bar ai-progress-bar"
      role="status"
      aria-live="polite"
      aria-label={`AI 照片品質分析進度 ${clamped} / ${progress.total}（${percent}%）`}
    >
      <div className="warmup-progress-copy">
        <strong>AI 正在分析模糊、對焦與最佳照片（{engineLabel(progress.engine)}）</strong>
        <span>完全離線分析，僅提供推薦標記，不會自動更改旗標</span>
      </div>
      <div className="warmup-progress-meter">
        <progress aria-label="AI 照片分析進度" max={progress.total || 1} value={clamped} />
        <output>{clamped} / {progress.total} · {percent}%</output>
      </div>
    </section>
  );
}
