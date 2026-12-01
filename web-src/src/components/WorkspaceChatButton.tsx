import { MessageSquare } from "lucide-react";
import { useTranslation } from "react-i18next";
import { Button } from "@/components/ui/button";
import {
  Popover,
  PopoverContent,
  PopoverTrigger,
} from "@/components/ui/popover";
import { WorkspaceChat } from "@/components/WorkspaceChat";

/** Tenant-only toolbar entry: the lease's workspace chat in a popover. */
export function WorkspaceChatButton() {
  const { t, i18n } = useTranslation();
  const label = t("lease.chat");
  return (
    <Popover>
      <PopoverTrigger asChild>
        <Button variant="ghost" size="icon" title={label} aria-label={label}>
          <MessageSquare className="h-4 w-4" />
        </Button>
      </PopoverTrigger>
      <PopoverContent
        align="end"
        aria-label={label}
        className="max-h-[min(36rem,calc(100dvh-6rem))] w-[min(28rem,calc(100vw-2rem))] overflow-y-auto"
      >
        <h2 className="text-sm font-semibold">{label}</h2>
        <WorkspaceChat zh={(i18n.language || "").startsWith("zh")} />
      </PopoverContent>
    </Popover>
  );
}
