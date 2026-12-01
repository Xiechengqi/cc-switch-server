import { useId, type ComponentType } from "react";
import { Lock } from "lucide-react";
import { useTranslation } from "react-i18next";
import { cn } from "@/lib/utils";

/** The one string every host-only control shows to a tenant. */
export const HOST_LOCKED_KEY = "lease.hostManaged";

/**
 * Locked body for a host-only panel in tenant scope. It replaces the panel
 * instead of wrapping it, so nothing of the host's configuration is fetched.
 */
export function HostLockedNotice({ className }: { className?: string }) {
  const { t } = useTranslation();
  return (
    <div
      role="note"
      className={cn(
        "flex items-center gap-2.5 rounded-lg border border-dashed border-border bg-muted/40 px-4 py-3 text-sm text-muted-foreground",
        className,
      )}
    >
      <Lock className="h-4 w-4 shrink-0" aria-hidden="true" />
      <span>{t(HOST_LOCKED_KEY)}</span>
    </div>
  );
}

/** Locked stand-in for a top-level Settings card, keeping the owner's slot and chrome. */
export function HostLockedCard({
  id,
  icon: Icon,
  iconClassName,
  title,
}: {
  id?: string;
  icon: ComponentType<{ className?: string }>;
  iconClassName?: string;
  title: string;
}) {
  const { t } = useTranslation();
  const titleId = useId();
  return (
    <section
      id={id}
      tabIndex={id ? -1 : undefined}
      aria-labelledby={titleId}
      className="scroll-mt-4 rounded-xl border border-border bg-muted/30 outline-none"
    >
      <div className="flex min-w-0 items-center gap-3 p-4">
        <div className="flex h-8 w-8 shrink-0 items-center justify-center rounded-lg bg-background ring-1 ring-border">
          <Icon className={cn("h-4 w-4 opacity-60", iconClassName)} />
        </div>
        <div className="min-w-0 space-y-1">
          <h3 id={titleId} className="text-sm font-medium leading-none text-muted-foreground">
            {title}
          </h3>
          <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
            <Lock className="h-3 w-3 shrink-0" aria-hidden="true" />
            <span className="min-w-0">{t(HOST_LOCKED_KEY)}</span>
          </p>
        </div>
      </div>
    </section>
  );
}

function HostLockedHint({ id, className }: { id: string; className?: string }) {
  const { t } = useTranslation();
  return (
    <p
      id={id}
      className={cn("flex items-center gap-1.5 text-xs text-muted-foreground", className)}
    >
      <Lock className="h-3 w-3 shrink-0" aria-hidden="true" />
      {t(HOST_LOCKED_KEY)}
    </p>
  );
}

/**
 * Locks one host-only control in place: callers add `locked` to `disabled`,
 * spread `lockProps` on the control and render `hint` next to it.
 */
export function useHostLock(locked: boolean, hintClassName?: string) {
  const { t } = useTranslation();
  const id = useId();
  return {
    locked,
    lockProps: locked
      ? { title: t(HOST_LOCKED_KEY), "aria-describedby": id }
      : {},
    hint: locked ? <HostLockedHint id={id} className={hintClassName} /> : null,
  };
}
