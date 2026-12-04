// The parts of `window.__TAURI__` (enabled by `withGlobalTauri`) that Narai's pages use.
interface Window {
  __TAURI__: {
    core: { invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> };
    event: { listen<T>(event: string, handler: (e: { payload: T }) => void): Promise<() => void> };
    app: { getVersion(): Promise<string> };
    window: { getCurrentWindow(): { close(): Promise<void> } };
  };
}

declare const GridStack: typeof import("gridstack").GridStack;
