import { Component, type ErrorInfo, type ReactNode } from "react";

type ErrorBoundaryProps = {
  children: ReactNode;
  title?: string;
  description?: string;
};

type ErrorBoundaryState = {
  errorMessage: string | null;
  componentStack: string | null;
};

export class ErrorBoundary extends Component<ErrorBoundaryProps, ErrorBoundaryState> {
  state: ErrorBoundaryState = {
    errorMessage: null,
    componentStack: null,
  };

  static getDerivedStateFromError(error: Error) {
    return { errorMessage: error.message, componentStack: null };
  }

  componentDidCatch(error: Error, errorInfo: ErrorInfo) {
    console.error("ClipPilot UI crashed", error, errorInfo);
    this.setState({ componentStack: errorInfo.componentStack || null });
  }

  private errorText() {
    const title = this.props.title ?? "界面临时出错";
    const parts = [
      title,
      this.state.errorMessage ? `Error: ${this.state.errorMessage}` : null,
      this.state.componentStack ? `Component stack:${this.state.componentStack}` : null,
    ];

    return parts.filter(Boolean).join("\n\n");
  }

  private async copyError() {
    try {
      await navigator.clipboard.writeText(this.errorText());
    } catch (error) {
      console.error("Failed to copy UI error", error);
    }
  }

  render() {
    if (this.state.errorMessage) {
      return (
        <section className="empty-state error-boundary-panel" role="alert">
          <strong>{this.props.title ?? "界面临时出错"}</strong>
          <span>
            {this.props.description ?? "ClipPilot 后台仍可能在运行。请先尝试重新加载界面；如果再次出现，把错误信息发给 Codex。"}
          </span>
          <code>{this.state.errorMessage}</code>
          {this.state.componentStack ? <pre>{this.state.componentStack}</pre> : null}
          <div className="inline-actions">
            <button className="ghost-button" type="button" onClick={() => void this.copyError()}>
              复制错误信息
            </button>
            <button className="primary-button" type="button" onClick={() => window.location.reload()}>
              重新加载界面
            </button>
          </div>
        </section>
      );
    }

    return this.props.children;
  }
}
