import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import type { ReactNode } from "react";
import { useIpc } from "../../lib/ipc-context";
import { platformKeys, useAppLockStatus } from "../../lib/platform-queries";
import { BrandMark } from "../../components/brand-mark";
import { LockScreen } from "./lock-screen";

/**
 * Gates the routed interface behind the application lock.
 *
 * While the lock status loads, a splash without ledger content is shown so a
 * locked start never flashes data. If the status cannot be read, the gate
 * fails open: the lock must not trap the user behind a broken command.
 *
 * Android engages the lock natively when the user leaves the task and sends an
 * event; WebView visibility events are not used, because they also fire around
 * system dialogs such as the notification permission prompt.
 */
export function LockGate({ children }: { children: ReactNode }) {
  const ipc = useIpc();
  const client = useQueryClient();
  const status = useAppLockStatus();

  useEffect(() => {
    const stopLocked = ipc.onAppLocked(() => {
      void client.invalidateQueries({ queryKey: platformKeys.appLock });
    });
    const stopResumed = ipc.onAppResumed(() => {
      // A background sync may have changed anything the interface shows.
      void client.invalidateQueries();
    });
    return () => {
      stopLocked();
      stopResumed();
    };
  }, [ipc, client]);

  if (status.isPending) {
    return (
      <div className="flex min-h-screen items-center justify-center bg-canvas">
        <BrandMark className="size-10 text-accent" />
      </div>
    );
  }
  if (status.isError) {
    return <>{children}</>;
  }
  if (status.data.enabled && status.data.locked) {
    return <LockScreen status={status.data} />;
  }
  return <>{children}</>;
}
