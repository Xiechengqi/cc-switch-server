import { useState, type ReactNode } from "react";
import type { TFunction } from "i18next";
import { Github, Sparkles } from "lucide-react";
import { ClaudeIcon, CodexIcon, DeepSeekIcon } from "@/components/BrandIcons";
import { ProviderIcon } from "@/components/ProviderIcon";
import {
  AntigravityAuthMethod, AntigravityOAuthSection, antigravityProviderForMethod,
  type AntigravityAuthProvider, type AntigravityLoginMethod,
} from "@/components/providers/forms/AntigravityOAuthSection";
import { AmazonQOAuthSection } from "@/components/providers/forms/AmazonQOAuthSection";
import { ClaudeOAuthSection } from "@/components/providers/forms/ClaudeOAuthSection";
import { CodeBuddyOAuthSection } from "@/components/providers/forms/CodeBuddyOAuthSection";
import { CodexOAuthSection } from "@/components/providers/forms/CodexOAuthSection";
import { CopilotAuthSection } from "@/components/providers/forms/CopilotAuthSection";
import { DeepSeekAccountSection } from "@/components/providers/forms/DeepSeekAccountSection";
import { GrokOAuthSection } from "@/components/providers/forms/GrokOAuthSection";
import { KiroOAuthSection } from "@/components/providers/forms/KiroOAuthSection";
import { KimiOAuthSection } from "@/components/providers/forms/KimiOAuthSection";
import { TraeOAuthSection } from "@/components/providers/forms/TraeOAuthSection";
import { QoderOAuthSection } from "@/components/providers/forms/QoderOAuthSection";
import type { ManagedAccountSectionProviderType } from "@/components/providers/forms/ManagedAccountSection";
import type { CodeBuddySite } from "@/lib/api/auth";
import type { BuddyProviderType } from "@/lib/api/providers";

interface AuthCenterProviderEntry {
  providerType: ManagedAccountSectionProviderType;
  value: string;
  icon: ReactNode;
  title: string;
  description: string;
  content: ReactNode;
}

interface BuddyLoginOptions {
  sites: Record<BuddyProviderType, CodeBuddySite>;
  onSiteChange: (product: BuddyProviderType, site: CodeBuddySite) => void;
}

function AntigravityAccounts({ providers }: { providers: AntigravityAuthProvider[] }) {
  const [selected, setSelected] = useState<AntigravityLoginMethod>("web_paste");
  const defaultMethod = providers.includes("agy_oauth") ? "web_paste" : "hub_localhost";
  const active = providers.includes(antigravityProviderForMethod(selected)) ? selected : defaultMethod;
  return (
    <div className="space-y-4">
      <AntigravityAuthMethod value={active} providers={providers} onChange={setSelected} />
      <AntigravityOAuthSection key={active} method={active} showLoggedInAccounts />
    </div>
  );
}

// Capabilities decide eligibility; this registry supplies the product-specific
// renderer. audit-ui-provider-matrix checks it against Rust account ownership.
export function getAuthCenterProviders(
  t: TFunction,
  buddy: BuddyLoginOptions,
  canShow: (providerType: string) => boolean,
): AuthCenterProviderEntry[] {
  const antigravity = ([
    { providerType: "agy_oauth" },
    { providerType: "antigravity_oauth" },
  ] as const).filter((entry) => canShow(entry.providerType));
  return [
    {
      providerType: "claude_oauth",
      value: "claude",
      icon: <ClaudeIcon size={20} />,
      title: "Claude Official",
      description: t("settings.authCenter.claudeOauthDescription"),
      content: <ClaudeOAuthSection showLoggedInAccounts />,
    },
    {
      providerType: "github_copilot",
      value: "copilot",
      icon: <Github className="h-5 w-5" />,
      title: "GitHub Copilot",
      description: t("settings.authCenter.copilotDescription"),
      content: <CopilotAuthSection showLoggedInAccounts />,
    },
    {
      providerType: "codex_oauth",
      value: "codex",
      icon: <CodexIcon size={20} />,
      title: "OpenAI OAuth",
      description: t("settings.authCenter.codexOauthDescription"),
      content: <CodexOAuthSection showLoggedInAccounts />,
    },
    {
      providerType: "grok_oauth",
      value: "grok",
      icon: <ProviderIcon icon="grok" name="Grok" size={24} />,
      title: "Grok OAuth",
      description: t("settings.authCenter.grokOauthDescription"),
      content: <GrokOAuthSection showLoggedInAccounts />,
    },
    {
      providerType: "kiro_oauth",
      value: "kiro",
      icon: <ProviderIcon icon="kiro" name="Kiro" size={24} />,
      title: "Kiro OAuth",
      description: t("settings.authCenter.kiroOauthDescription"),
      content: <KiroOAuthSection showLoggedInAccounts />,
    },
    {
      providerType: "amazon_q_oauth",
      value: "amazon-q",
      icon: <ProviderIcon icon="aws" name="Amazon Q" size={24} />,
      title: t("amazonQOauth.title"),
      description: t("amazonQOauth.description"),
      content: <AmazonQOAuthSection showLoggedInAccounts />,
    },
    {
      providerType: "kimi_code",
      value: "kimi-code",
      icon: <ProviderIcon icon="kimi" name="Kimi OAuth" size={24} />,
      title: "Kimi OAuth",
      description: t("kimiOauth.description"),
      content: <KimiOAuthSection showLoggedInAccounts />,
    },
    {
      providerType: "qoder_cosy",
      value: "qoder-cosy",
      icon: <ProviderIcon icon="qoder" name="Qoder OAuth" size={24} />,
      title: "Qoder OAuth",
      description: t("qoderOauth.description"),
      content: <QoderOAuthSection showLoggedInAccounts />,
    },
    {
      providerType: "codebuddy_oauth",
      value: "codebuddy",
      icon: <ProviderIcon icon="codebuddy" name="CodeBuddy" size={24} />,
      title: "CodeBuddy OAuth",
      description: t("settings.authCenter.codeBuddyOauthDescription"),
      content: (
        <CodeBuddyOAuthSection
          authProvider="codebuddy_oauth"
          context="auth-center"
          showLoggedInAccounts
          loginSite={buddy.sites.codebuddy_oauth}
          onLoginSiteChange={(site) => buddy.onSiteChange("codebuddy_oauth", site)}
        />
      ),
    },
    {
      providerType: "workbuddy_oauth",
      value: "workbuddy",
      icon: <ProviderIcon icon="workbuddy" name="WorkBuddy" size={24} />,
      title: "WorkBuddy OAuth",
      description: t("settings.authCenter.workBuddyOauthDescription"),
      content: (
        <CodeBuddyOAuthSection
          authProvider="workbuddy_oauth"
          context="auth-center"
          showLoggedInAccounts
          loginSite={buddy.sites.workbuddy_oauth}
          onLoginSiteChange={(site) => buddy.onSiteChange("workbuddy_oauth", site)}
        />
      ),
    },
    {
      providerType: "trae_solo", value: "trae_solo",
      icon: <Sparkles className="h-5 w-5" />, title: "Trae CN Solo",
      description: t("settings.authCenter.trae_solo", { defaultValue: "国内 SOLO 账号，支持原生工具调用。" }),
      content: <TraeOAuthSection authProvider="trae_solo" showLoggedInAccounts />,
    },
    {
      providerType: "trae_raw_chat", value: "trae_raw_chat",
      icon: <Sparkles className="h-5 w-5" />, title: "Trae CN raw_chat",
      description: t("settings.authCenter.trae_raw_chat", { defaultValue: "国内聊天账号，支持图片输入，可选工具提示词模拟。" }),
      content: <TraeOAuthSection authProvider="trae_raw_chat" showLoggedInAccounts />,
    },
    {
      providerType: "trae_raw_chat_intl", value: "trae_raw_chat_intl",
      icon: <Sparkles className="h-5 w-5" />, title: "Trae Intl raw_chat",
      description: t("settings.authCenter.trae_raw_chat_intl", { defaultValue: "国际站聊天账号，使用独立凭据并指定上游模型。" }),
      content: <TraeOAuthSection authProvider="trae_raw_chat_intl" showLoggedInAccounts />,
    },
    ...(antigravity.length ? [{
      providerType: antigravity[0].providerType,
      value: "antigravity",
      icon: <Sparkles className="h-5 w-5" />,
      title: "Antigravity",
      description: t("settings.authCenter.antigravityOauthDescription"),
      content: <AntigravityAccounts providers={antigravity.map((entry) => entry.providerType)} />,
    }] : []),
    {
      providerType: "deepseek_account",
      value: "deepseek",
      icon: <DeepSeekIcon size={20} />,
      title: "DeepSeek(Account)",
      description: t("settings.authCenter.deepseekAccountDescription"),
      content: <DeepSeekAccountSection showLoggedInAccounts />,
    },
  ];
}
