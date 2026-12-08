import { Component, type ErrorInfo, type ReactNode } from "react";

type ErrorBoundaryProps = {
  children: ReactNode;
};

type ErrorBoundaryState = {
  error: Error | null;
};

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = { error: null };

  static getDerivedStateFromError(error: Error): ErrorBoundaryState {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Cadris UI error:", error, info.componentStack);
  }

  render() {
    if (this.state.error) {
      return (
        <main className="app" data-theme="midnight">
          <section className="empty empty-guide" role="alert">
            <h1>介面發生未預期的錯誤</h1>
            <p className="empty-lede">
              你的原始照片與已儲存的審片決定均未受影響，可重新載入介面繼續使用。
            </p>
            <p className="empty-help">{this.state.error.message}</p>
            <button
              type="button"
              className="primary open-library-button"
              onClick={() => window.location.reload()}
            >
              重新載入 Cadris
            </button>
          </section>
        </main>
      );
    }
    return this.props.children;
  }
}
