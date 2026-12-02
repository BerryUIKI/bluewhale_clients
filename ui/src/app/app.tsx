import { useMemo } from "react";
import { RouterProvider, createHashRouter } from "react-router-dom";
import { LockGate } from "../features/lock/lock-gate";
import { desktopIpcClient } from "../lib/ipc-client";
import type { IpcClient } from "../lib/ipc-context";
import { AppErrorBoundary } from "./error-boundary";
import { AppProviders } from "./providers";
import { routes } from "./routes";

/** The application shell. */
export function App({ ipc = desktopIpcClient }: { ipc?: IpcClient }) {
  const router = useMemo(() => createHashRouter(routes), []);

  return (
    <AppProviders ipc={ipc}>
      <AppErrorBoundary>
        <LockGate>
          <RouterProvider router={router} />
        </LockGate>
      </AppErrorBoundary>
    </AppProviders>
  );
}
