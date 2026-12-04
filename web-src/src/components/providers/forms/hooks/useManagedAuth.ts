import { useState, useCallback, useRef, useEffect } from "react";
import { useQuery, useMutation, useQueryClient } from "@tanstack/react-query";
import { authApi } from "@/lib/api";
import type {
  ManagedAuthProvider,
  ManagedAuthAccount,
  ManagedAuthStatus,
  ManagedAuthDeviceCodeResponse,
  QoderSite,
  CodeBuddySite,
} from "@/lib/api";
import { oauthQuotaRootKey } from "@/lib/query/oauthQuotaKeys";

type PollingState = "idle" | "polling" | "success" | "error";

interface ManagedAuthStartParams {
  operationGeneration: number;
  oauthFlowMode?: "web_paste" | "localhost" | "cli" | "cli_manual" | "device";
  kiroLoginProvider?: "google" | "github" | null;
  qoderSite?: QoderSite | null;
  codeBuddySite?: CodeBuddySite | null;
  accountId?: string | null;
}

interface ManagedAuthCallbackParams {
  operationGeneration: number;
  deviceCode: string;
  callbackUrl: string;
  inFlightPoll: Promise<ManagedAuthAccount | null> | null;
}

export function useManagedAuth(
  authProvider: ManagedAuthProvider,
  githubDomain?: string,
) {
  const queryClient = useQueryClient();
  const queryKey = ["managed-auth-status", authProvider];

  const [pollingState, setPollingState] = useState<PollingState>("idle");
  const [deviceCode, setDeviceCode] =
    useState<ManagedAuthDeviceCodeResponse | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [isSubmittingCode, setIsSubmittingCode] = useState(false);
  const cancelOnUnmountRef = useRef<ManagedAuthDeviceCodeResponse | null>(null);
  const submittingPasteRef = useRef(false);
  // Only the current start may consume this secret. Mutation variables are cached.
  const pendingAgyClient = useRef<authApi.AgyOAuthClientInput | null>(null);

  const pollingIntervalRef = useRef<ReturnType<typeof setInterval> | null>(
    null,
  );
  const pollingTimeoutRef = useRef<ReturnType<typeof setTimeout> | null>(null);
  const operationGenerationRef = useRef(0);
  const pollingGenerationRef = useRef(0);
  const resumePollingRef = useRef<(() => void) | null>(null);
  const pollRequestRef = useRef<Promise<ManagedAuthAccount | null> | null>(null);

  const {
    data: authStatus,
    isLoading: isLoadingStatus,
    isFetching: isFetchingStatus,
    isError: isStatusError,
    error: statusQueryError,
    refetch: refetchStatus,
  } = useQuery<ManagedAuthStatus>({
    queryKey,
    queryFn: () => authApi.authGetStatus(authProvider),
    staleTime: 30000,
  });

  const invalidateManagedAccountViews = useCallback(
    () =>
      Promise.all([
        queryClient.invalidateQueries({ queryKey }),
        queryClient.invalidateQueries({ queryKey: ["managed-auth-accounts"] }),
        queryClient.invalidateQueries({ queryKey: ["account-checkin"] }),
        queryClient.invalidateQueries({ queryKey: ["subscription"] }),
        queryClient.invalidateQueries({
          queryKey: oauthQuotaRootKey(authProvider),
        }),
        queryClient.invalidateQueries({ queryKey: ["providers"] }),
        queryClient.invalidateQueries({ queryKey: ["share"] }),
      ]),
    [authProvider, queryClient],
  );

  const stopPolling = useCallback(() => {
    pollingGenerationRef.current += 1;
    resumePollingRef.current = null;
    pollRequestRef.current = null;
    if (pollingIntervalRef.current) {
      clearInterval(pollingIntervalRef.current);
      pollingIntervalRef.current = null;
    }
    if (pollingTimeoutRef.current) {
      clearTimeout(pollingTimeoutRef.current);
      pollingTimeoutRef.current = null;
    }
  }, []);

  const beginOperation = useCallback(() => {
    pendingAgyClient.current = null;
    operationGenerationRef.current += 1;
    return operationGenerationRef.current;
  }, []);

  const isCurrentOperation = useCallback(
    (generation: number) => operationGenerationRef.current === generation,
    [],
  );

  const retireOperation = useCallback((generation: number) => {
    if (operationGenerationRef.current !== generation) return null;
    operationGenerationRef.current += 1;
    return operationGenerationRef.current;
  }, []);

  const cancelRemoteLogin = useCallback(
    async (activeDeviceCode: string) => {
      if (cancelOnUnmountRef.current?.device_code === activeDeviceCode) {
        cancelOnUnmountRef.current = null;
        submittingPasteRef.current = false;
      }
      try {
        await authApi.authCancelLogin(authProvider, activeDeviceCode);
      } catch {
        console.warn("[ManagedAuth] Failed to cancel remote auth session");
      }
    },
    [authProvider],
  );

  useEffect(() => {
    return () => {
      pendingAgyClient.current = null;
      operationGenerationRef.current += 1;
      stopPolling();
      if (cancelOnUnmountRef.current) {
        void cancelRemoteLogin(cancelOnUnmountRef.current.device_code);
      }
    };
  }, [cancelRemoteLogin, stopPolling]);

  const startLoginMutation = useMutation({
    retry: false,
    mutationFn: async (params: ManagedAuthStartParams) => {
      if (!isCurrentOperation(params.operationGeneration)) throw new Error("OAuth session is not active.");
      const client = pendingAgyClient.current;
      pendingAgyClient.current = null;
      if (client) return authApi.authStartAgyLoginWithClient(client);
      return authApi.authStartLogin(
        authProvider,
        githubDomain,
        params.oauthFlowMode,
        params.kiroLoginProvider,
        params.qoderSite,
        params.codeBuddySite,
        params.accountId,
      );
    },
    onSuccess: async (response, params) => {
      const generation = params.operationGeneration;
      if (!isCurrentOperation(generation)) {
        void cancelRemoteLogin(response.device_code);
        return;
      }
      setDeviceCode(response);
      setPollingState("polling");
      setError(null);

      if (response.flow === "web_paste" || authProvider === "agy_oauth" || authProvider === "antigravity_oauth") {
        // Switching Antigravity methods retires the old callback as well as a pending code paste.
        cancelOnUnmountRef.current = response;
        setIsSubmittingCode(false);
      }
      if (response.flow === "cli_manual" || response.flow === "web_paste") {
        pollingTimeoutRef.current = setTimeout(() => {
          if (retireOperation(generation) === null) return;
          stopPolling();
          if (response.flow === "web_paste") {
            void cancelRemoteLogin(response.device_code);
            setDeviceCode(null);
            setIsSubmittingCode(false);
          }
          setPollingState("error");
          setError("OAuth session expired. Please try again.");
        }, response.expires_in * 1000);
        return;
      }

      // Add a small buffer on top of GitHub's suggested interval to avoid
      // hitting slow_down responses too aggressively during device polling.
      const interval = Math.max((response.interval || 5) + 3, 8) * 1000;
      const expiresAt = Date.now() + response.expires_in * 1000;

      const pollOnce = async () => {
        if (!isCurrentOperation(generation)) return;
        const pollingGeneration = pollingGenerationRef.current;
        const isCurrentPoll = () =>
          isCurrentOperation(generation) &&
          pollingGenerationRef.current === pollingGeneration;
        if (Date.now() > expiresAt) {
          if (retireOperation(generation) === null) return;
          stopPolling();
          setPollingState("error");
          setError("Device code expired. Please try again.");
          return;
        }

        try {
          const request = authApi.authPollForAccount(
            authProvider,
            response.device_code,
            githubDomain,
            response.state,
          );
          pollRequestRef.current = request;
          const newAccount = await request;
          if (!isCurrentPoll()) return;
          if (newAccount) {
            const completionGeneration = retireOperation(generation);
            if (completionGeneration === null) return;
            cancelOnUnmountRef.current = null;
            stopPolling();
            setPollingState("success");
            await invalidateManagedAccountViews();
            if (!isCurrentOperation(completionGeneration)) return;
            setPollingState("idle");
            setDeviceCode(null);
            setError(null);
            return;
          }
        } catch (e) {
          if (!isCurrentPoll()) return;
          const errorMessage = e instanceof Error ? e.message : String(e);
          if (
            !errorMessage.includes("pending") &&
            !errorMessage.includes("slow_down")
          ) {
            if (retireOperation(generation) === null) return;
            stopPolling();
            setPollingState("error");
            setError(errorMessage);
            return;
          }
        }

        if (!isCurrentPoll()) return;
        pollingIntervalRef.current = setTimeout(() => {
          void pollOnce();
        }, interval);
      };

      resumePollingRef.current = () => void pollOnce();
      void pollOnce();
      pollingTimeoutRef.current = setTimeout(() => {
        if (retireOperation(generation) === null) return;
        stopPolling();
        setPollingState("error");
        setError("Device code expired. Please try again.");
      }, response.expires_in * 1000);
    },
    onError: (e, params) => {
      if (retireOperation(params.operationGeneration) === null) return;
      stopPolling();
      setPollingState("error");
      setError(e instanceof Error ? e.message : String(e));
    },
  });

  const submitOauthCallbackMutation = useMutation({
    mutationFn: async (params: ManagedAuthCallbackParams) => {
      // A poll may already have persisted the automatic callback's account.
      // Wait for that result before manually consuming the same flow.
      const polledAccount = await params.inFlightPoll?.catch(() => null);
      if (!isCurrentOperation(params.operationGeneration)) {
        throw new Error("OAuth session is not active.");
      }
      if (polledAccount) return polledAccount;
      return authApi.authSubmitOauthCallback(
        authProvider,
        params.deviceCode,
        params.callbackUrl,
      );
    },
    onSuccess: async (_, params) => {
      const completionGeneration = retireOperation(params.operationGeneration);
      if (completionGeneration === null) return;
      stopPolling();
      setPollingState("success");
      await refetchStatus();
      await invalidateManagedAccountViews();
      if (!isCurrentOperation(completionGeneration)) return;
      setPollingState("idle");
      setDeviceCode(null);
      setError(null);
    },
    onError: (e, params) => {
      if (!isCurrentOperation(params.operationGeneration)) return;
      setError(e instanceof Error ? e.message : String(e));
      resumePollingRef.current?.();
    },
  });

  const logoutMutation = useMutation({
    mutationFn: () => authApi.authLogout(authProvider),
    onMutate: () => setError(null),
    onSuccess: async () => {
      setPollingState("idle");
      setDeviceCode(null);
      setError(null);
      queryClient.setQueryData(queryKey, {
        provider: authProvider,
        authenticated: false,
        default_account_id: null,
        codex_oauth:
          authProvider === "codex_oauth"
            ? {
                status: "unconfigured",
                accountCount: 0,
                activeAccountId: null,
              }
            : null,
        accounts: [],
      });
      await invalidateManagedAccountViews();
    },
    onError: async (e) => {
      console.error("[ManagedAuth] Failed to logout:", e);
      setError(e instanceof Error ? e.message : String(e));
      await refetchStatus();
    },
  });

  const removeAccountMutation = useMutation({
    mutationFn: (accountId: string) =>
      authApi.authRemoveAccount(authProvider, accountId),
    onMutate: () => setError(null),
    onSuccess: async () => {
      setPollingState("idle");
      setDeviceCode(null);
      setError(null);
      await refetchStatus();
      await invalidateManagedAccountViews();
    },
    onError: (e) => {
      console.error("[ManagedAuth] Failed to remove account:", e);
      setError(e instanceof Error ? e.message : String(e));
    },
  });

  const setDefaultAccountMutation = useMutation({
    mutationFn: (accountId: string) =>
      authApi.authSetDefaultAccount(authProvider, accountId),
    onMutate: () => setError(null),
    onSuccess: async () => {
      setError(null);
      await refetchStatus();
      await invalidateManagedAccountViews();
    },
    onError: (e) => {
      console.error("[ManagedAuth] Failed to set default account:", e);
      setError(e instanceof Error ? e.message : String(e));
    },
  });

  const setWorkspaceMutation = useMutation({
    mutationFn: (params: { accountId: string; workspaceId: string }) =>
      authApi.authSetWorkspace(
        authProvider,
        params.accountId,
        params.workspaceId,
      ),
    onMutate: () => setError(null),
    onSuccess: async () => {
      setError(null);
      await refetchStatus();
      await invalidateManagedAccountViews();
    },
    onError: (e) => {
      console.error("[ManagedAuth] Failed to set workspace:", e);
      setError(e instanceof Error ? e.message : String(e));
    },
  });

  const startAuth = useCallback(
    (
      oauthFlowMode?:
        "web_paste" | "localhost" | "cli" | "cli_manual" | "device",
      options?: {
        agyOAuthClient?: authApi.AgyOAuthClientInput;
        kiroLoginProvider?: "google" | "github" | null;
        qoderSite?: QoderSite | null;
        codeBuddySite?: CodeBuddySite | null;
        accountId?: string | null;
      },
    ) => {
      const activeDeviceCode = deviceCode?.device_code;
      stopPolling();
      const operationGeneration = beginOperation();
      if (activeDeviceCode) {
        void cancelRemoteLogin(activeDeviceCode);
      }
      setPollingState("idle");
      setDeviceCode(null);
      setError(null);
      if (authProvider === "agy_oauth" && oauthFlowMode === "web_paste") {
        pendingAgyClient.current = options?.agyOAuthClient ?? null;
      }
      startLoginMutation.mutate({
        operationGeneration,
        oauthFlowMode,
        kiroLoginProvider: options?.kiroLoginProvider,
        qoderSite: options?.qoderSite,
        codeBuddySite: options?.codeBuddySite,
        accountId: options?.accountId,
      });
    },
    [
      authProvider,
      beginOperation,
      cancelRemoteLogin,
      deviceCode?.device_code,
      startLoginMutation,
      stopPolling,
    ],
  );

  const startDefaultAuth = useCallback(() => startAuth(), [startAuth]);

  // Keep the single-use code out of the query/mutation cache. Only the live
  // operation may bind the returned account, including after a view switch.
  async function submitPasteCode(
    code: string,
    onAccount?: (account: ManagedAuthAccount) => void,
    agyClient?: authApi.AgyOAuthClientInput,
  ) {
    const session = cancelOnUnmountRef.current;
    if (session?.flow !== "web_paste" || submittingPasteRef.current) return;
    const generation = operationGenerationRef.current;
    submittingPasteRef.current = true;
    setIsSubmittingCode(true);
    let account: ManagedAuthAccount;
    try {
      account = await authApi.authSubmitOauthCode(
        authProvider, session.device_code, code.trim(), session.session_id, agyClient,
      );
    } catch (e) {
      if (retireOperation(generation) === null) return;
      stopPolling();
      void cancelRemoteLogin(session.device_code);
      setDeviceCode(null);
      setIsSubmittingCode(false);
      setPollingState("error");
      setError(e instanceof Error ? e.message : String(e));
      // A lost response may follow a successful import.
      void invalidateManagedAccountViews();
      return;
    }
    if (retireOperation(generation) !== null) {
      stopPolling();
      cancelOnUnmountRef.current = null;
      submittingPasteRef.current = false;
      setIsSubmittingCode(false);
      setDeviceCode(null);
      setError(null);
      setPollingState("idle");
      onAccount?.(account);
    }
    await invalidateManagedAccountViews();
  }

  const cancelAuth = useCallback(() => {
    const activeDeviceCode = deviceCode?.device_code;
    beginOperation();
    stopPolling();
    setPollingState("idle");
    setDeviceCode(null);
    setIsSubmittingCode(false);
    setError(null);
    if (activeDeviceCode) {
      void cancelRemoteLogin(activeDeviceCode);
    }
  }, [beginOperation, cancelRemoteLogin, deviceCode?.device_code, stopPolling]);

  const submitOauthCallback = useCallback(
    (callbackUrl: string) => {
      const activeDeviceCode = deviceCode?.device_code;
      if (!activeDeviceCode) {
        return Promise.reject(new Error("OAuth session is not active."));
      }
      // Manual completion may consume the flow before an older poll returns.
      // Retire those polls, retaining the expiry deadline and retry on failure.
      pollingGenerationRef.current += 1;
      if (pollingIntervalRef.current) {
        clearTimeout(pollingIntervalRef.current);
        pollingIntervalRef.current = null;
      }
      setError(null);
      return submitOauthCallbackMutation.mutateAsync({
        operationGeneration: operationGenerationRef.current,
        deviceCode: activeDeviceCode,
        callbackUrl,
        inFlightPoll: pollRequestRef.current,
      });
    },
    [deviceCode?.device_code, submitOauthCallbackMutation],
  );

  const logout = useCallback(() => {
    const activeDeviceCode = deviceCode?.device_code;
    beginOperation();
    stopPolling();
    setPollingState("idle");
    setDeviceCode(null);
    setError(null);
    if (activeDeviceCode) {
      void cancelRemoteLogin(activeDeviceCode).then(() => {
        logoutMutation.mutate();
      });
      return;
    }
    logoutMutation.mutate();
  }, [
    beginOperation,
    cancelRemoteLogin,
    deviceCode?.device_code,
    logoutMutation,
    stopPolling,
  ]);

  const logoutAsync = useCallback(async () => {
    const activeDeviceCode = deviceCode?.device_code;
    beginOperation();
    stopPolling();
    setPollingState("idle");
    setDeviceCode(null);
    setError(null);
    if (activeDeviceCode) {
      await cancelRemoteLogin(activeDeviceCode);
    }
    return logoutMutation.mutateAsync();
  }, [
    beginOperation,
    cancelRemoteLogin,
    deviceCode?.device_code,
    logoutMutation,
    stopPolling,
  ]);

  const removeAccount = useCallback(
    (accountId: string) => {
      removeAccountMutation.mutate(accountId);
    },
    [removeAccountMutation],
  );

  const setDefaultAccount = useCallback(
    (accountId: string) => {
      setDefaultAccountMutation.mutate(accountId);
    },
    [setDefaultAccountMutation],
  );

  const setWorkspace = useCallback(
    (accountId: string, workspaceId: string) => {
      setWorkspaceMutation.mutate({ accountId, workspaceId });
    },
    [setWorkspaceMutation],
  );

  const accounts = authStatus?.accounts ?? [];
  const codexSelection = authStatus?.codex_oauth ?? null;
  const statusErrorMessage = statusQueryError
    ? statusQueryError instanceof Error
      ? statusQueryError.message
      : String(statusQueryError)
    : null;

  return {
    authStatus,
    isLoadingStatus,
    isFetchingStatus,
    isStatusError,
    accounts,
    hasAnyAccount: accounts.length > 0,
    isAuthenticated: authStatus?.authenticated ?? false,
    defaultAccountId: authStatus?.default_account_id ?? null,
    codexSelection,
    activeCodexAccountId: codexSelection?.activeAccountId ?? null,
    needsCodexAccountSelection: codexSelection?.status === "needs_selection",
    migrationError: authStatus?.migration_error ?? null,
    pollingState,
    deviceCode,
    error: error ?? statusErrorMessage,
    isPolling: pollingState === "polling",
    isAddingAccount: startLoginMutation.isPending || pollingState === "polling",
    isRemovingAccount: removeAccountMutation.isPending,
    isSettingDefaultAccount: setDefaultAccountMutation.isPending,
    isSettingWorkspace: setWorkspaceMutation.isPending,
    isSubmittingOauthCallback: submitOauthCallbackMutation.isPending,
    startAuth: startDefaultAuth,
    addAccount: startDefaultAuth,
    addAccountWithMode: startAuth,
    isSubmittingCode,
    submitPasteCode,
    cancelAuth,
    logout,
    logoutAsync,
    removeAccount,
    removeAccountAsync: removeAccountMutation.mutateAsync,
    setDefaultAccount,
    selectActiveCodexAccount: setDefaultAccountMutation.mutateAsync,
    setWorkspace,
    submitOauthCallback,
    refetchStatus,
    invalidateAccountViews: invalidateManagedAccountViews,
  };
}
