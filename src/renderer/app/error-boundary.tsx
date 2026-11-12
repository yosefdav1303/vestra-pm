import { Component, type ErrorInfo, type ReactNode } from "react";
import { Button } from "@/renderer/components/ui/button";

type Props = { children: ReactNode };
type State = { error: Error | null };

/** Menangkap error render agar satu kegagalan tidak memutihkan seluruh app. */
export class ErrorBoundary extends Component<Props, State> {
  state: State = { error: null };

  static getDerivedStateFromError(error: Error): State {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("Vestra render error", error, info.componentStack);
  }

  render() {
    if (!this.state.error) return this.props.children;

    return (
      <div className="grid min-h-screen place-items-center bg-background px-6">
        <div className="w-full max-w-md rounded-xl border border-border/70 bg-card/40 p-6">
          <p className="text-[10.5px] font-bold uppercase tracking-[0.14em] text-muted-foreground">
            Terjadi kesalahan
          </p>
          <h1 className="mt-2 font-display text-2xl font-extrabold tracking-tight">
            Renderer berhenti di layar ini
          </h1>
          <p className="mt-3 break-words text-[12.5px] leading-6 text-muted-foreground">
            {this.state.error.message}
          </p>
          <div className="mt-5 flex gap-2">
            <Button onClick={() => this.setState({ error: null })}>
              Coba lagi
            </Button>
            <Button variant="outline" onClick={() => window.location.reload()}>
              Muat ulang
            </Button>
          </div>
        </div>
      </div>
    );
  }
}
