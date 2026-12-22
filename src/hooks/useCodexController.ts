import { savedAuthorizationApp } from "../utils/authorizationApp";
import { useApiAccountEditor } from "./useApiAccountEditor";
import { useConfirmation } from "./useConfirmation";
import type { LocalProjectMergeRequest } from "../components/LocalProjectDialogs";
import { appendLocalProjectNotice, composeLocalProjectSwitchNotice, createLocalProjectSwitchFlow, createLocalProjectRecoveryFlow, createProjectCommandGate, localizeProjectSharingError } from "../utils/localProjectSwitch";
import { useResetCredits } from "./useResetCredits";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { relaunch } from "@tauri-apps/plugin-process";
import { check } from "@tauri-apps/plugin-updater";
import { PROJECT_LATEST_RELEASE_URL } from "../constants/externalLinks";
import { useI18n } from "../i18n/I18nProvider";
import { localizeBackendError } from "../i18n/backendErrors";
import { DEFAULT_LOCALE } from "../i18n/catalog";
import type { MessageCatalog } from "../i18n/catalog";
import type {
  AccountSummary,
  AccountWarmupResult,
  ApiProxyKey,
  ApiProxyKeyUsageLogEntry,
  ApiProxyStatus,
  ApiProxyUsageMetric,
  ApiProxyUsageRange,
  ApiProxyUsageStats,
  AppSettings,
  AuthJsonImportInput,
  CloudflaredStatus,
  CodexCostAnalyticsProgress,
  CodexCostAnalyticsSnapshot,
  CodexTokenUsageSnapshot,
  CreateApiProxyKeyInput,
  CreateApiAccountInput,
  DeleteCodexSessionResult,
  ImportAccountsResult,
  InstalledEditorApp,
  Notice,
  OauthCallbackFinishedEvent,
  PendingUpdateInfo,
  PreparedOauthLogin,
  RemoteDeployProgress,
  RemoteProxyStatus,
  RemoteServerConfig,
  StartCloudflaredTunnelInput,
  SwitchAccountResult,
  LocalProjectSwitchPreview,
  TestApiAccountConnectionInput,
  TestApiAccountConnectionResult,
  UpdateApiProxyKeyInput,
  UpdateSettingsOptions,
} from "../types/app";
import {
  pickBestSmartSwitchAccount,
  sortAccountsByRemaining,
} from "../utils/accountRanking";
import {
  getLatestChangelogEntry,
  getUnreleasedChangelogEntry,
} from "../utils/changelog";

import { buildUsageRefreshNotice } from "../utils/usageRefreshNotice";
import { persistLocaleWhenReady } from "../utils/localePersistence";
import { createDeferredInitialization } from "../utils/deferredInitialization";

const COST_ANALYTICS_STALE_MS = 30 * 60 * 1000;
const UPDATE_CHECK_MS = 60 * 60 * 1000;
const API_PROXY_POLL_MS = 4_000;
const API_PROXY_USAGE_POLL_MS = 15_000;
const CLOUDFLARED_POLL_MS = 3_000;
const MAIN_WINDOW_VISIBILITY_CHANGED_EVENT = "main-window-visibility-changed";
const PERIODIC_USAGE_REFRESHED_EVENT = "periodic-usage-refreshed";
const DEFAULT_API_PROXY_USAGE_RANGE: ApiProxyUsageRange = "24h";
const DEFAULT_API_PROXY_USAGE_METRIC: ApiProxyUsageMetric = "calls";
const API_PROXY_USAGE_RANGE_SECONDS: Record<ApiProxyUsageRange, number> = {
  "1h": 3_600,
  "24h": 86_400,
  "7d": 604_800,
  "14d": 1_209_600,
  "30d": 2_592_000,
};
const DEFAULT_SETTINGS: AppSettings = {
  launchAtStartup: false,
  trayUsageDisplayMode: "oneWeekRemaining",
  trayUsageTitleShowWindowLabels: false,
  macosTrayProxyPool: false,
  macosTrayTextIconStyle: "codexTools",
  windowsTrayIconStyle: "gradientNumberPlate",
  trayQuotaIconVisible: true,
  macosTrayLogoRingShowPercentage: true,
  windowsTaskbarWidgetPlacement: "left",
  windowsQuotaOnboardingCompleted: false,
  macosQuotaOnboardingCompleted: false,
  launchCodexAfterSwitch: true,
  preserveLocalProjects: true,
  smartSwitchIncludeApi: false,
  launchCodexAsAdmin: false,
  codexLaunchPath: null,
  syncOpencodeOpenaiAuth: false,
  restartOpencodeDesktopOnSwitch: false,
  restartEditorsOnSwitch: false,
  restartEditorTargets: [],
  autoStartApiProxy: false,
  apiProxyPort: 8787,
  apiProxyLoadBalanceMode: "average",
  accountOrder: [],
  apiProxySequentialFiveHourLimitPercent: 80,
  apiProxyDisabledModels: [],
  modelDetection: {
    enabled: false,
    intervalHours: 24,
    model: "gpt-6.2-sol",
    minConfidence: 90,
    accountIds: [],
  },
  modelDetectionResults: {},
  autoAccountWarmupEnabled: false,
  autoAccountWarmupScheduleEnabled: false,
  autoAccountWarmupStartMinute: 360,
  autoAccountWarmupEndMinute: 1320,
  autoAccountWarmupAccountIds: [],
  codexAnalyticsWeeklyBudgetUsd: null,
  remoteServers: [],
  locale: DEFAULT_LOCALE,
  skippedUpdateVersion: null,
};
const DEFAULT_API_PROXY_STATUS: ApiProxyStatus = {
  running: false,
  port: null,
  apiKey: null,
  baseUrl: null,
  lanBaseUrl: null,
  codexProxyBound: false,
  codexProxyRestoreAvailable: false,
  codexProxyBaseUrl: null,
  codexProxyConfigPath: null,
  activeAccountKey: null,
  activeAccountId: null,
  activeAccountLabel: null,
  agyInstalled: false,
  agyBaseUrl: null,
  lastError: null,
};
const DEFAULT_CLOUDFLARED_STATUS: CloudflaredStatus = {
  installed: false,
  binaryPath: null,
  running: false,
  tunnelMode: null,
  publicUrl: null,
  customHostname: null,
  useHttp2: false,
  lastError: null,
};

function buildImportNotice(
  result: ImportAccountsResult,
  prefix: string,
  notices: MessageCatalog["notices"],
  locale: string,
): Notice {
  const successCount = result.importedCount + result.updatedCount;
  const failureCount = result.failures.length;
  const firstFailure = result.failures[0];

  if (successCount === 0) {
    if (firstFailure) {
      return {
        type: "error",
        message: notices.importFailedWithSource(
          prefix,
          firstFailure.source,
          firstFailure.error,
        ),
      };
    }
    return {
      type: "error",
      message: notices.importFailedNoValidJson(prefix),
    };
  }

  const segments: string[] = [];
  if (result.importedCount > 0) {
    segments.push(notices.importSummaryAdded(result.importedCount));
  }
  if (result.updatedCount > 0) {
    segments.push(notices.importSummaryUpdated(result.updatedCount));
  }
  if (failureCount > 0) {
    segments.push(notices.importSummaryFailed(failureCount));
  }

  const suffix =
    failureCount > 0 && firstFailure
      ? notices.importSummaryFirstFailure(
          firstFailure.source,
          firstFailure.error,
        )
      : "";
  const listFormatter = new Intl.ListFormat(locale, {
    style: "short",
    type: "conjunction",
  });

  return {
    type: failureCount > 0 ? "info" : "ok",
    message: notices.importSummaryDone(
      prefix,
      listFormatter.format(segments),
      suffix,
    ),
  };
}

function buildRemoteProxyFallback(
  server: RemoteServerConfig,
  lastError: string,
): RemoteProxyStatus {
  return {
    installed: false,
    serviceInstalled: false,
    running: false,
    enabled: false,
    serviceName: `codex-tools-proxyd-${server.id}.service`,
    pid: null,
    baseUrl: `http://${server.host}:${server.listenPort}/v1`,
    apiKey: null,
    lastError,
  };
}

export function useCodexController(
  activeTab: "accounts" | "analytics" | "proxy" | "settings",
  codexActive = true,
) {
  const { copy, locale } = useI18n();
  const loadedLocaleRef = useRef(locale);
  const [accounts, setAccounts] = useState<AccountSummary[]>([]);
  const [tokenUsage, setTokenUsage] = useState<CodexTokenUsageSnapshot | null>(
    null,
  );
  const [tokenUsageError, setTokenUsageError] = useState<string | null>(null);
  const [mainWindowShown, setMainWindowShown] = useState(true);
  const [mainWindowMinimized, setMainWindowMinimized] = useState(false);
  const [documentVisible, setDocumentVisible] = useState(
    () => typeof document === "undefined" || document.visibilityState !== "hidden",
  );
  const mainWindowVisible =
    mainWindowShown && !mainWindowMinimized && documentVisible;
  const [costAnalytics, setCostAnalytics] =
    useState<CodexCostAnalyticsSnapshot | null>(null);
  const [costAnalyticsError, setCostAnalyticsError] = useState<string | null>(
    null,
  );
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [usageRefreshInFlight, setUsageRefreshInFlight] = useState(false);
  const [initialUsageRefreshPending, setInitialUsageRefreshPending] =
    useState(true);
  const [usageRefreshError, setUsageRefreshError] = useState<string | null>(null);
  const [refreshingTokenUsage, setRefreshingTokenUsage] = useState(false);
  const [addDialogOpen, setAddDialogOpen] = useState(false);
  const [reauthorizeAccount, setReauthorizeAccount] =
    useState<AccountSummary | null>(null);
  const [importingAccounts, setImportingAccounts] = useState(false);
  const [oauthWaitingForCallback, setOauthWaitingForCallback] = useState(false);
  const [exportingAccounts, setExportingAccounts] = useState(false);
  const [apiProxyStatus, setApiProxyStatus] = useState<ApiProxyStatus>(
    DEFAULT_API_PROXY_STATUS,
  );
  const [apiProxyKeys, setApiProxyKeys] = useState<ApiProxyKey[]>([]);
  const [apiProxyKeyLogs, setApiProxyKeyLogs] = useState<
    ApiProxyKeyUsageLogEntry[]
  >([]);
  const [apiProxyKeysLoading, setApiProxyKeysLoading] = useState(true);
  const [apiProxySupportedModels, setApiProxySupportedModels] = useState<
    string[]
  >([]);
  const [apiProxyUsageStats, setApiProxyUsageStats] =
    useState<ApiProxyUsageStats | null>(null);
  const [apiProxyUsageLoading, setApiProxyUsageLoading] = useState(true);
  const [apiProxyUsageClearing, setApiProxyUsageClearing] = useState(false);
  const [apiProxyUsageExporting, setApiProxyUsageExporting] = useState(false);
  const [costAnalyticsLoading, setCostAnalyticsLoading] = useState(true);
  const [costAnalyticsExporting, setCostAnalyticsExporting] = useState<
    "csv" | "json" | null
  >(null);
  const [costAnalyticsProgress, setCostAnalyticsProgress] =
    useState<CodexCostAnalyticsProgress | null>(null);
  const costAnalyticsRefreshInFlightRef = useRef(false);
  const costAnalyticsRefreshPromiseRef = useRef<
    Promise<CodexCostAnalyticsSnapshot | null> | null
  >(null);
  const costAnalyticsLatestProgressRef =
    useRef<CodexCostAnalyticsProgress | null>(null);
  const costAnalyticsProgressClearTimerRef = useRef<number | null>(null);
  const [apiProxyUsageRange, setApiProxyUsageRange] =
    useState<ApiProxyUsageRange>(DEFAULT_API_PROXY_USAGE_RANGE);
  const [apiProxyUsageMetric, setApiProxyUsageMetric] =
    useState<ApiProxyUsageMetric>(DEFAULT_API_PROXY_USAGE_METRIC);
  const [cloudflaredStatus, setCloudflaredStatus] = useState<CloudflaredStatus>(
    DEFAULT_CLOUDFLARED_STATUS,
  );
  const [remoteProxyStatusesRaw, setRemoteProxyStatusesRaw] = useState<
    Record<string, RemoteProxyStatus>
  >({});
  const [remoteProxyLogs, setRemoteProxyLogs] = useState<
    Record<string, string>
  >({});
  const [remoteDeployProgress, setRemoteDeployProgress] =
    useState<RemoteDeployProgress | null>(null);
  const [startingApiProxy, setStartingApiProxy] = useState(false);
  const [stoppingApiProxy, setStoppingApiProxy] = useState(false);
  const [refreshingApiProxyKey, setRefreshingApiProxyKey] = useState(false);
  const [bindingCodexProxy, setBindingCodexProxy] = useState(false);
  const [restoringCodexProxy, setRestoringCodexProxy] = useState(false);
  const [savingApiProxyKey, setSavingApiProxyKey] = useState(false);
  const [refreshingRemoteProxyId, setRefreshingRemoteProxyId] = useState<
    string | null
  >(null);
  const [deployingRemoteProxyId, setDeployingRemoteProxyId] = useState<
    string | null
  >(null);
  const [startingRemoteProxyId, setStartingRemoteProxyId] = useState<
    string | null
  >(null);
  const [stoppingRemoteProxyId, setStoppingRemoteProxyId] = useState<
    string | null
  >(null);
  const [readingRemoteLogsId, setReadingRemoteLogsId] = useState<string | null>(
    null,
  );
  const [installingDependencyName, setInstallingDependencyName] = useState<
    string | null
  >(null);
  const [installingDependencyTargetId, setInstallingDependencyTargetId] =
    useState<string | null>(null);
  const [installingCloudflared, setInstallingCloudflared] = useState(false);
  const [startingCloudflared, setStartingCloudflared] = useState(false);
  const [stoppingCloudflared, setStoppingCloudflared] = useState(false);
  const [switchingId, setSwitchingId] = useState<string | null>(null);
  const [warmingAccountId, setWarmingAccountId] = useState<string | null>(null);
  const [renamingAccountId, setRenamingAccountId] = useState<string | null>(
    null,
  );
  const [deleteCandidate, setDeleteCandidate] = useState<AccountSummary | null>(
    null,
  );
  const [deletingAccountId, setDeletingAccountId] = useState<string | null>(
    null,
  );
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [installingUpdate, setInstallingUpdate] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<string | null>(null);
  const [pendingUpdate, setPendingUpdate] = useState<PendingUpdateInfo | null>(
    null,
  );
  const [updateDialogOpen, setUpdateDialogOpen] = useState(false);
  const [notice, setNotice] = useState<Notice | null>(null);
  const [recoveryRequired, setRecoveryRequired] = useState(false);
  const [recoveringLocalProjects, setRecoveringLocalProjects] = useState(false);
  const projectCommands = useRef(createProjectCommandGate(invoke, () => setRecoveryRequired(true)));
  const [switchLocalProjects] = useState(createLocalProjectSwitchFlow);
  const [recoverLocalProjects] = useState(createLocalProjectRecoveryFlow);
  const [initializeBackground] = useState(createDeferredInitialization);
  const [initializeCodexUsage] = useState(createDeferredInitialization);
  const { pending: localProjectMergeRequest, request: requestLocalProjectMerge, answer: answerLocalProjectMerge } = useConfirmation<LocalProjectMergeRequest>();
  const { pending: localProjectRecoveryConfirmation, request: requestLocalProjectRecovery, answer: answerLocalProjectRecovery } = useConfirmation<boolean>();
  useEffect(() => {
    if (recoveryRequired) answerLocalProjectMerge(false);
  }, [answerLocalProjectMerge, recoveryRequired]);
  const [settings, setSettings] = useState<AppSettings>(DEFAULT_SETTINGS);
  const [settingsLoaded, setSettingsLoaded] = useState(false);
  const [savingSettings, setSavingSettings] = useState(false);
  const [detectingAccountId, setDetectingAccountId] = useState("");
  const [installedEditorApps, setInstalledEditorApps] = useState<
    InstalledEditorApp[]
  >([]);
  const [hasOpencodeDesktopApp, setHasOpencodeDesktopApp] = useState(false);
  const installingUpdateRef = useRef(false);
  const settingsUpdateQueueRef = useRef<Promise<void>>(Promise.resolve());
  const settingsRef = useRef<AppSettings>(DEFAULT_SETTINGS);
  const apiProxyUsageLoadSeqRef = useRef(0);
  const apiProxyUsagePollInFlightRef = useRef(false);
  const remoteProxyStatusesRawRef = useRef<Record<string, RemoteProxyStatus>>({});
  const remoteProxyAutoRedeployInFlightRef = useRef(false);
  const remoteProxyAutoRedeployRef = useRef<() => Promise<void>>(async () => {});
  const tokenUsageRefreshInFlightRef = useRef(false);
  const usageBootstrapStartedRef = useRef(false);
  const usageRefreshCountRef = useRef(0);
  const usageRefreshSequenceRef = useRef(0);
  const costAnalyticsProgressVisibleRef = useRef(false);
  const reloginPromptedAccountKeysRef = useRef<Set<string>>(new Set());
  const profileIntegrityPromptedRef = useRef(false);
  const switchInFlightRef = useRef(false);

  const sortedAccounts = useMemo(
    () => sortAccountsByRemaining(accounts),
    [accounts],
  );
  const accountAuthBusy =
    importingAccounts || oauthWaitingForCallback || switchingId !== null || warmingAccountId !== null;

  const localizeError = useCallback(
    (error: string) => localizeProjectSharingError(error, copy.localProjects) ?? localizeBackendError(error, locale),
    [copy.localProjects, locale],
  );

  const localizeAccounts = useCallback(
    (items: AccountSummary[]) =>
      items.map((account) => ({
        ...account,
        usageError: account.usageError
          ? localizeError(account.usageError)
          : null,
        authRefreshError: account.authRefreshError
          ? localizeError(account.authRefreshError)
          : null,
        profileIntegrityError: account.profileIntegrityError
          ? localizeError(account.profileIntegrityError)
          : null,
        profileLastValidationError: account.profileLastValidationError
          ? localizeError(account.profileLastValidationError)
          : null,
      })),
    [localizeError],
  );

  const applyAccounts = useCallback(
    (items: AccountSummary[], options?: { notifyBlocked?: boolean }) => {
      const localized = localizeAccounts(items);
      setAccounts(localized);

      const activeBlockedKeys = new Set(
        localized
          .filter(
            (account) => account.authRefreshBlocked && account.authRefreshError,
          )
          .map((account) => account.accountKey),
      );
      reloginPromptedAccountKeysRef.current.forEach((accountKey) => {
        if (!activeBlockedKeys.has(accountKey)) {
          reloginPromptedAccountKeysRef.current.delete(accountKey);
        }
      });

      if (options?.notifyBlocked === false) {
        return false;
      }

      const nextBlockedAccount = localized.find(
        (account) =>
          account.authRefreshBlocked &&
          account.authRefreshError &&
          !reloginPromptedAccountKeysRef.current.has(account.accountKey),
      );
      if (!nextBlockedAccount) {
        return false;
      }

      reloginPromptedAccountKeysRef.current.add(nextBlockedAccount.accountKey);
      setNotice({
        type: "info",
        message: copy.notices.reloginRequired(nextBlockedAccount.label),
      });
      return true;
    },
    [copy.notices, localizeAccounts],
  );

  const { resettingAccountId, onUseResetCredit } = useResetCredits({
    busy: recoveryRequired || accountAuthBusy,
    invokeCommand: projectCommands.current.invoke,
    applyAccounts,
    setNotice,
    localizeError,
  });
  const authBusy = recoveryRequired || accountAuthBusy || resettingAccountId !== null;

  const localizeApiProxyStatus = useCallback(
    (status: ApiProxyStatus): ApiProxyStatus => ({
      ...status,
      lastError: status.lastError ? localizeError(status.lastError) : null,
    }),
    [localizeError],
  );

  const localizeCloudflaredStatus = useCallback(
    (status: CloudflaredStatus): CloudflaredStatus => ({
      ...status,
      lastError: status.lastError ? localizeError(status.lastError) : null,
    }),
    [localizeError],
  );

  const localizeRemoteProxyStatus = useCallback(
    (status: RemoteProxyStatus): RemoteProxyStatus => ({
      ...status,
      lastError: status.lastError ? localizeError(status.lastError) : null,
    }),
    [localizeError],
  );

  const localizeImportResult = useCallback(
    (result: ImportAccountsResult): ImportAccountsResult => ({
      ...result,
      failures: result.failures.map((failure) => ({
        ...failure,
        error: localizeError(failure.error),
      })),
    }),
    [localizeError],
  );

  const remoteProxyStatuses = useMemo<Record<string, RemoteProxyStatus>>(
    () =>
      Object.fromEntries(
        Object.entries(remoteProxyStatusesRaw).map(([id, status]) => [
          id,
          localizeRemoteProxyStatus(status),
        ]),
      ),
    [localizeRemoteProxyStatus, remoteProxyStatusesRaw],
  );

  useEffect(() => {
    remoteProxyStatusesRawRef.current = remoteProxyStatusesRaw;
  }, [remoteProxyStatusesRaw]);

  const loadAccounts = useCallback(async () => {
    const data = await projectCommands.current.invoke<AccountSummary[]>("list_accounts");
    applyAccounts(data);
    return data;
  }, [applyAccounts]);

  const maybeShowProfileIntegrityNotice = useCallback(
    (items: AccountSummary[]) => {
      if (profileIntegrityPromptedRef.current) {
        return;
      }
      const incompleteCount = items.filter(
        (account) => account.profileIntegrityError,
      ).length;
      if (incompleteCount <= 0) {
        return;
      }
      profileIntegrityPromptedRef.current = true;
      setNotice({
        type: "info",
        message: copy.notices.profileIntegrityWarning(incompleteCount),
      });
    },
    [copy.notices],
  );

  const loadSettings = useCallback(async () => {
    const data = await projectCommands.current.invoke<AppSettings>("get_app_settings");
    settingsRef.current = data;
    setSettings(data);
    setSettingsLoaded(true);
  }, []);

  useEffect(() => {
    const running = listen<string>("model-detection-running", (event) =>
      setDetectingAccountId(event.payload),
    );
    const results = listen<AppSettings["modelDetectionResults"]>("model-detection-results", (event) => {
      settingsRef.current = { ...settingsRef.current, modelDetectionResults: event.payload };
      setSettings((current) => ({ ...current, modelDetectionResults: event.payload }));
    });
    return () => {
      for (const listener of [running, results]) void listener.then((stop) => stop()).catch(() => {});
    };
  }, []);

  const detectAccountModel = async (id: string) => {
    try {
      await projectCommands.current.invoke("detect_account_model", { id });
    } catch (error) {
      setNotice({ type: "error", message: localizeError(String(error)) });
    }
  };

  const onRecoverLocalProjects = useCallback(async () => {
    try {
      const recovered = await recoverLocalProjects({
        confirm: () => requestLocalProjectRecovery(true),
        recover: async () => {
          setRecoveringLocalProjects(true);
          return projectCommands.current.invoke<boolean>("recover_local_project_switch", {});
        },
        reload: async () => {
          projectCommands.current.allowRecoveryReload();
          await loadSettings();
          await loadAccounts();
        },
      });
      if (recovered === null) return;
      projectCommands.current.finishRecovery();
      setRecoveryRequired(false);
      setInitialUsageRefreshPending(false);
      setNotice({ type: "info", message: recovered ? copy.localProjects.recovered : copy.localProjects.noRecovery });
    } catch (error) {
      projectCommands.current.requireRecovery();
      setNotice({ type: "error", message: localizeProjectSharingError(String(error), copy.localProjects) ?? copy.localProjects.errors.generic });
    } finally {
      setRecoveringLocalProjects(false);
    }
  }, [copy.localProjects, loadAccounts, loadSettings, recoverLocalProjects, requestLocalProjectRecovery]);

  const loadInstalledEditorApps = useCallback(async () => {
    try {
      const data = await projectCommands.current.invoke<InstalledEditorApp[]>(
        "list_installed_editor_apps",
      );
      setInstalledEditorApps(data);
    } catch {
      setInstalledEditorApps([]);
    }
  }, []);

  const loadOpencodeDesktopAppInstalled = useCallback(async () => {
    try {
      const installed = await projectCommands.current.invoke<boolean>(
        "is_opencode_desktop_app_installed",
      );
      setHasOpencodeDesktopApp(installed);
    } catch {
      setHasOpencodeDesktopApp(false);
    }
  }, []);

  const loadApiProxyStatus = useCallback(async () => {
    try {
      const data = await projectCommands.current.invoke<ApiProxyStatus>("get_api_proxy_status");
      setApiProxyStatus(localizeApiProxyStatus(data));
    } catch {
      setApiProxyStatus(DEFAULT_API_PROXY_STATUS);
    }
  }, [localizeApiProxyStatus]);

  const loadApiProxyKeys = useCallback(async () => {
    setApiProxyKeysLoading(true);
    try {
      const data = await projectCommands.current.invoke<ApiProxyKey[]>("list_api_proxy_keys");
      setApiProxyKeys(Array.isArray(data) ? data : []);
    } catch {
      setApiProxyKeys([]);
    } finally {
      setApiProxyKeysLoading(false);
    }
  }, []);

  const loadApiProxyKeyLogs = useCallback(
    async (options?: { silent?: boolean }) => {
      try {
        const data = await projectCommands.current.invoke<ApiProxyKeyUsageLogEntry[]>(
          "get_api_proxy_key_usage_logs",
          {
            limit: 200,
          },
        );
        setApiProxyKeyLogs(Array.isArray(data) ? data : []);
      } catch {
        if (options?.silent !== true) {
          setApiProxyKeyLogs([]);
        }
      }
    },
    [],
  );

  const loadApiProxySupportedModels = useCallback(async () => {
    try {
      const data = await projectCommands.current.invoke<string[]>("get_api_proxy_supported_models");
      setApiProxySupportedModels(Array.isArray(data) ? data : []);
    } catch {
      setApiProxySupportedModels([]);
    }
  }, []);

  useEffect(() => {
    if (!settingsLoaded || recoveryRequired) return;
    const timer = window.setInterval(() => void loadApiProxySupportedModels(), 60 * 60 * 1000);
    return () => window.clearInterval(timer);
  }, [loadApiProxySupportedModels, settingsLoaded, recoveryRequired]);

  const loadApiProxyUsageStats = useCallback(
    async (range: ApiProxyUsageRange, options?: { silent?: boolean }) => {
      const isSilent = options?.silent === true;
      if (isSilent) {
        if (apiProxyUsagePollInFlightRef.current) {
          return;
        }
        apiProxyUsagePollInFlightRef.current = true;
      } else {
        setApiProxyUsageStats(null);
        setApiProxyUsageLoading(true);
      }

      const requestId = ++apiProxyUsageLoadSeqRef.current;

      try {
        const data = await projectCommands.current.invoke<ApiProxyUsageStats>(
          "get_api_proxy_usage_stats",
          {
            rangeSeconds: API_PROXY_USAGE_RANGE_SECONDS[range],
          },
        );
        if (requestId !== apiProxyUsageLoadSeqRef.current) {
          return;
        }
        setApiProxyUsageStats(data);
      } catch {
        if (requestId !== apiProxyUsageLoadSeqRef.current) {
          return;
        }
      } finally {
        if (isSilent) {
          apiProxyUsagePollInFlightRef.current = false;
        } else if (requestId === apiProxyUsageLoadSeqRef.current) {
          setApiProxyUsageLoading(false);
        }
      }
    },
    [],
  );

  const loadCloudflaredStatus = useCallback(async () => {
    try {
      const data = await projectCommands.current.invoke<CloudflaredStatus>("get_cloudflared_status");
      setCloudflaredStatus(localizeCloudflaredStatus(data));
    } catch {
      setCloudflaredStatus(DEFAULT_CLOUDFLARED_STATUS);
    }
  }, [localizeCloudflaredStatus]);

  const updateSettings = useCallback(
    async (patch: Partial<AppSettings>, options?: UpdateSettingsOptions) => {
      const shouldLockUi = !options?.keepInteractive;
      const task = async () => {
        if (shouldLockUi) {
          setSavingSettings(true);
        }

        try {
          const data = await projectCommands.current.invoke<AppSettings>("update_app_settings", {
            patch,
          });
          settingsRef.current = data;
          setSettings(data);
          if (!options?.silent) {
            setNotice({ type: "ok", message: copy.notices.settingsUpdated });
          }
        } catch (error) {
          setNotice({
            type: "error",
            message: copy.notices.updateSettingsFailed(
              localizeError(String(error)),
            ),
          });
          if (options?.throwOnError) {
            throw error;
          }
        } finally {
          if (shouldLockUi) {
            setSavingSettings(false);
          }
        }
      };

      const run = settingsUpdateQueueRef.current.then(task, task);
      settingsUpdateQueueRef.current = run.then(
        () => undefined,
        () => undefined,
      );
      return run;
    },
    [copy.notices, localizeError],
  );

  useEffect(() => {
    // Local/browser preferences are available before the account store. Wait for
    // its successful read, then use the same queued, recovery-gated settings path.
    void persistLocaleWhenReady({
      locale,
      persistedLocale: settings.locale,
      settingsLoaded,
      recoveryRequired,
    }, (patch) => updateSettings(patch, {
      silent: true, keepInteractive: true, throwOnError: true,
    })).catch(() => {
      // updateSettings already reports a localized error and detects recovery.
    });
  }, [locale, settings.locale, settingsLoaded, recoveryRequired, updateSettings]);

  const refreshUsage = useCallback(
    async (
      quiet = false,
      forceAuthRefresh = false,
      initialRefresh = false,
      source: "startup" | "account-import" | "manual" =
        "manual",
    ) => {
      const requestId = usageRefreshSequenceRef.current + 1;
      usageRefreshSequenceRef.current = requestId;
      usageRefreshCountRef.current += 1;
      setUsageRefreshInFlight(true);
      setUsageRefreshError(null);

      try {
        if (!quiet) {
          setRefreshing(true);
        }
        const data = await projectCommands.current.invoke<AccountSummary[]>("refresh_all_usage", {
          forceAuthRefresh,
          source,
        });
        const promptedRelogin = applyAccounts(data);
        if (requestId === usageRefreshSequenceRef.current) {
          setUsageRefreshError(null);
        }
        if (!quiet && !promptedRelogin) {
          setNotice(buildUsageRefreshNotice(data, copy));
        }
      } catch (error) {
        const localizedError = localizeError(String(error));
        if (requestId === usageRefreshSequenceRef.current) {
          setUsageRefreshError(localizedError);
        }
        if (!quiet) {
          setNotice({
            type: "error",
            message: copy.notices.refreshFailed(localizedError),
          });
        }
      } finally {
        if (initialRefresh) {
          setInitialUsageRefreshPending(false);
        }
        usageRefreshCountRef.current = Math.max(
          0,
          usageRefreshCountRef.current - 1,
        );
        if (usageRefreshCountRef.current === 0) {
          setUsageRefreshInFlight(false);
        }
        if (!quiet) {
          setRefreshing(false);
        }
      }
    },
    [applyAccounts, copy, localizeError],
  );

  const refreshTokenUsage = useCallback(
    async (quiet = false) => {
      if (tokenUsageRefreshInFlightRef.current) {
        return;
      }
      tokenUsageRefreshInFlightRef.current = true;
      try {
        if (!quiet) {
          setRefreshingTokenUsage(true);
        }
        const data = await projectCommands.current.invoke<CodexTokenUsageSnapshot>(
          "get_codex_token_usage",
        );
        setTokenUsage(data);
        setTokenUsageError(null);
      } catch (error) {
        const localized = localizeError(String(error));
        setTokenUsageError(localized);
        if (!quiet) {
          setNotice({
            type: "error",
            message: copy.notices.refreshFailed(localized),
          });
        }
      } finally {
        tokenUsageRefreshInFlightRef.current = false;
        if (!quiet) {
          setRefreshingTokenUsage(false);
        }
      }
    },
    [copy.notices, localizeError],
  );

  const loadCostAnalytics = useCallback(
    async (quiet = false) => {
      try {
        if (!quiet) {
          setCostAnalyticsLoading(true);
        }
        const data = await projectCommands.current.invoke<CodexCostAnalyticsSnapshot | null>(
          "get_cached_codex_cost_analytics",
        );
        if (data) {
          setCostAnalytics(data);
          setCostAnalyticsError(null);
        }
        return data;
      } catch (error) {
        const localized = localizeError(String(error));
        setCostAnalyticsError(localized);
        if (!quiet) {
          setNotice({
            type: "error",
            message: copy.notices.refreshFailed(localized),
          });
        }
        return null;
      } finally {
        if (!costAnalyticsRefreshInFlightRef.current) {
          setCostAnalyticsLoading(false);
        }
      }
    },
    [copy.notices, localizeError],
  );

  const refreshCostAnalytics = useCallback(
    async (quiet = false) => {
      const initialProgress: CodexCostAnalyticsProgress = {
        stage: "scanning",
        processedFiles: 0,
        totalFiles: 0,
        percent: 0,
        currentPath: null,
      };
      if (costAnalyticsRefreshInFlightRef.current) {
        if (!quiet && !costAnalyticsProgressVisibleRef.current) {
          if (costAnalyticsProgressClearTimerRef.current !== null) {
            window.clearTimeout(costAnalyticsProgressClearTimerRef.current);
            costAnalyticsProgressClearTimerRef.current = null;
          }
          costAnalyticsProgressVisibleRef.current = true;
          setCostAnalyticsLoading(true);
          setCostAnalyticsProgress(
            costAnalyticsLatestProgressRef.current ?? initialProgress,
          );
        }
        return costAnalyticsRefreshPromiseRef.current;
      }
      if (costAnalyticsProgressClearTimerRef.current !== null) {
        window.clearTimeout(costAnalyticsProgressClearTimerRef.current);
        costAnalyticsProgressClearTimerRef.current = null;
      }
      costAnalyticsRefreshInFlightRef.current = true;
      costAnalyticsProgressVisibleRef.current = !quiet;
      costAnalyticsLatestProgressRef.current = initialProgress;
      if (!quiet) {
        setCostAnalyticsLoading(true);
        setCostAnalyticsProgress(initialProgress);
      }
      const task = (async () => {
        try {
          const data = await projectCommands.current.invoke<CodexCostAnalyticsSnapshot>(
            "refresh_codex_cost_analytics",
          );
          setCostAnalytics(data);
          setCostAnalyticsError(null);
          return data;
        } catch (error) {
          const localized = localizeError(String(error));
          setCostAnalyticsError(localized);
          if (costAnalyticsProgressVisibleRef.current) {
            setNotice({
              type: "error",
              message: copy.notices.refreshFailed(localized),
            });
          }
          return null;
        } finally {
          costAnalyticsRefreshInFlightRef.current = false;
          costAnalyticsRefreshPromiseRef.current = null;
          costAnalyticsLatestProgressRef.current = null;
          const shouldClearVisibleProgress =
            costAnalyticsProgressVisibleRef.current;
          costAnalyticsProgressVisibleRef.current = false;
          setCostAnalyticsLoading(false);
          if (shouldClearVisibleProgress) {
            costAnalyticsProgressClearTimerRef.current = window.setTimeout(() => {
              costAnalyticsProgressClearTimerRef.current = null;
              setCostAnalyticsProgress(null);
            }, 600);
          }
        }
      })();
      costAnalyticsRefreshPromiseRef.current = task;
      return task;
    },
    [copy.notices, localizeError],
  );

  const exportCostAnalytics = useCallback(
    async (format: "csv" | "json") => {
      if (costAnalyticsExporting) {
        return;
      }

      setCostAnalyticsExporting(format);
      try {
        const exportedPath = await projectCommands.current.invoke<string | null>(
          "export_codex_cost_analytics",
          {
            format,
          },
        );
        if (exportedPath) {
          setNotice({
            type: "ok",
            message: copy.notices.codexAnalyticsExported,
          });
        }
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.codexAnalyticsExportFailed(
            localizeError(String(error)),
          ),
        });
      } finally {
        setCostAnalyticsExporting(null);
      }
    },
    [copy.notices, costAnalyticsExporting, localizeError],
  );

  const onDeleteCodexSession = useCallback(
    async (session: { sessionId: string; sourcePath: string }) => {
      try {
        const result = await projectCommands.current.invoke<DeleteCodexSessionResult>(
          "delete_codex_session",
          {
            sourcePath: session.sourcePath,
            sessionId: session.sessionId,
          },
        );
        setNotice({
          type: "ok",
          message: copy.notices.codexSessionDeleted(result.sessionId),
        });
        await refreshCostAnalytics(true);
      } catch (error) {
        const message = localizeError(String(error));
        setNotice({
          type: "error",
          message: copy.notices.codexSessionDeleteFailed(message),
        });
        throw new Error(message);
      }
    },
    [copy.notices, localizeError, refreshCostAnalytics],
  );

  const applyImportResult = useCallback(
    async (result: ImportAccountsResult, prefix: string) => {
      const successCount = result.importedCount + result.updatedCount;
      if (successCount > 0) {
        await loadAccounts();
        void remoteProxyAutoRedeployRef.current();
      }

      if (successCount > 0 && result.failures.length === 0) {
        setAddDialogOpen(false);
      }

      setNotice(buildImportNotice(result, prefix, copy.notices, locale));
    },
    [copy.notices, loadAccounts, locale],
  );

  useEffect(() => {
    installingUpdateRef.current = installingUpdate;
  }, [installingUpdate]);

  useEffect(() => {
    if (!notice) {
      return;
    }
    const ttl = notice.type === "error" ? 6_000 : 3_500;
    const timer = window.setTimeout(() => {
      setNotice((current) => (current === notice ? null : current));
    }, ttl);
    return () => {
      window.clearTimeout(timer);
    };
  }, [notice]);

  const installPendingUpdate = useCallback(
    async (knownUpdate?: NonNullable<Awaited<ReturnType<typeof check>>>) => {
      if (installingUpdateRef.current) {
        return;
      }

      if (!knownUpdate && pendingUpdate?.debugPreview) {
        setPendingUpdate(null);
        setUpdateProgress(null);
        setUpdateDialogOpen(false);
        return;
      }

      setInstallingUpdate(true);
      setUpdateProgress(copy.notices.preparingUpdateDownload);
      try {
        const update = knownUpdate ?? (await check());
        if (!update) {
          setPendingUpdate(null);
          setUpdateDialogOpen(false);
          setNotice({ type: "ok", message: copy.notices.alreadyLatest });
          return;
        }

        let totalBytes = 0;
        let downloadedBytes = 0;
        await update.downloadAndInstall((event) => {
          if (event.event === "Started") {
            totalBytes = event.data.contentLength ?? 0;
            downloadedBytes = 0;
            setUpdateProgress(copy.notices.updateDownloadStarted);
          } else if (event.event === "Progress") {
            downloadedBytes += event.data.chunkLength;
            if (totalBytes > 0) {
              const percentValue = Math.min(
                100,
                Math.round((downloadedBytes / totalBytes) * 100),
              );
              setUpdateProgress(
                copy.notices.updateDownloadingPercent(percentValue),
              );
            } else {
              setUpdateProgress(copy.notices.updateDownloading);
            }
          } else if (event.event === "Finished") {
            setUpdateProgress(copy.notices.updateDownloadFinished);
          }
        });

        setUpdateProgress(copy.notices.updateInstalling);
        await relaunch();
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.updateInstallFailed(
            localizeError(String(error)),
          ),
        });
        setUpdateProgress(null);
      } finally {
        setInstallingUpdate(false);
      }
    },
    [copy.notices, localizeError, pendingUpdate?.debugPreview],
  );

  const checkForAppUpdate = useCallback(
    async (quiet = false) => {
      if (!quiet) {
        setCheckingUpdate(true);
      }
      try {
        const update = await check();
        if (update) {
          if (
            quiet &&
            settingsRef.current.skippedUpdateVersion === update.version
          ) {
            return;
          }

          setUpdateProgress(null);
          setPendingUpdate({
            currentVersion: update.currentVersion,
            version: update.version,
            body: update.body,
            date: update.date,
          });
          setUpdateDialogOpen(true);
          if (!quiet) {
            setNotice({
              type: "info",
              message: copy.notices.foundNewVersion(
                update.version,
                update.currentVersion,
              ),
            });
          }
        } else {
          setPendingUpdate(null);
          setUpdateDialogOpen(false);
          setUpdateProgress(null);
          if (!quiet) {
            setNotice({ type: "ok", message: copy.notices.alreadyLatest });
          }
        }
      } catch (error) {
        if (!quiet) {
          setNotice({
            type: "error",
            message: copy.notices.updateCheckFailed(
              localizeError(String(error)),
            ),
          });
        }
      } finally {
        if (!quiet) {
          setCheckingUpdate(false);
        }
      }
    },
    [copy.notices, localizeError],
  );

  const openManualDownloadPage = useCallback(async () => {
    try {
      await projectCommands.current.invoke("open_external_url", { url: PROJECT_LATEST_RELEASE_URL });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.openManualDownloadFailed(
          localizeError(String(error)),
        ),
      });
    }
  }, [copy.notices, localizeError]);

  const openExternalUrl = useCallback(
    async (url: string) => {
      try {
        await projectCommands.current.invoke("open_external_url", { url });
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.openExternalFailed(
            localizeError(String(error)),
          ),
        });
      }
    },
    [copy.notices, localizeError],
  );

  const closeUpdateDialog = useCallback(() => {
    setUpdateDialogOpen(false);
  }, []);

  const openDebugUpdateDialog = useCallback(() => {
    const latestChangelogEntry =
      getUnreleasedChangelogEntry(locale) ?? getLatestChangelogEntry(locale);
    const version = latestChangelogEntry?.version ?? "0.0.0";
    const body = latestChangelogEntry?.items
      .map((item, index) => `${index + 1}. ${item}`)
      .join("\n");

    setUpdateProgress(null);
    setPendingUpdate({
      currentVersion: "debug-local",
      version,
      body,
      date: new Date().toISOString().slice(0, 10),
      debugPreview: true,
    });
    setUpdateDialogOpen(true);
  }, [locale]);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;

    void listen<boolean>(MAIN_WINDOW_VISIBILITY_CHANGED_EVENT, (event) => {
      if (!disposed) {
        setMainWindowShown(event.payload);
      }
    })
      .then((fn) => {
        if (disposed) {
          void fn();
          return;
        }
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      if (unlisten) {
        void unlisten();
      }
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;

    void listen<AccountSummary[]>(
      PERIODIC_USAGE_REFRESHED_EVENT,
      (event) => {
        if (!disposed) {
          applyAccounts(event.payload);
          setUsageRefreshError(null);
        }
      },
    )
      .then((fn) => {
        if (disposed) {
          void fn();
          return;
        }
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      if (unlisten) {
        void unlisten();
      }
    };
  }, [applyAccounts]);

  useEffect(() => {
    let disposed = false;
    let unlistenResized: UnlistenFn | null = null;
    const currentWindow = getCurrentWindow();

    const syncMinimized = async () => {
      try {
        const minimized = await currentWindow.isMinimized();
        if (!disposed) {
          setMainWindowMinimized(minimized);
        }
      } catch {
        // Browser-only previews do not provide a native window.
      }
    };
    const syncDocumentVisibility = () => {
      setDocumentVisible(document.visibilityState !== "hidden");
    };

    document.addEventListener("visibilitychange", syncDocumentVisibility);
    void currentWindow
      .onResized(() => {
        void syncMinimized();
      })
      .then((unlisten) => {
        if (disposed) {
          void unlisten();
          return;
        }
        unlistenResized = unlisten;
      })
      .catch(() => {});
    void syncMinimized();

    return () => {
      disposed = true;
      document.removeEventListener(
        "visibilitychange",
        syncDocumentVisibility,
      );
      if (unlistenResized) {
        void unlistenResized();
      }
    };
  }, []);

  const skipPendingUpdateVersion = useCallback(async () => {
    if (!pendingUpdate) {
      return;
    }

    setPendingUpdate(null);
    setUpdateProgress(null);
    setUpdateDialogOpen(false);

    if (pendingUpdate.debugPreview) {
      return;
    }

    await updateSettings(
      { skippedUpdateVersion: pendingUpdate.version },
      { silent: true, keepInteractive: true },
    );
  }, [pendingUpdate, updateSettings]);

  useEffect(() => {
    if (usageBootstrapStartedRef.current) {
      return;
    }
    usageBootstrapStartedRef.current = true;

    const bootstrap = async () => {
      try {
        // 账号列表和已缓存用量都来自本地存储，必须优先完成，不能被
        // 代理统计或网络请求阻塞首屏。编辑器仅在进入设置页时扫描。
        const initialAccounts = await loadAccounts();
        maybeShowProfileIntegrityNotice(initialAccounts);
      } catch (error) {
        setNotice({ type: "error", message: localizeError(String(error)) });
        setInitialUsageRefreshPending(false);
        return;
      } finally {
        setLoading(false);
      }

      try {
        await loadSettings();
      } catch (error) {
        setNotice({ type: "error", message: localizeError(String(error)) });
      }
    };

    void bootstrap();
  }, [
    loadAccounts,
    loadSettings,
    maybeShowProfileIntegrityNotice,
    localizeError,
  ]);

  useEffect(() => {
    // Startup can stop before these tasks when a transaction needs recovery.
    // A successful settings reload enables them; recovery resets the one-run
    // guard so keys/models and loading flags are refreshed after it finishes.
    void initializeBackground({ settingsLoaded, recoveryRequired }, [
      loadApiProxySupportedModels,
      loadApiProxyKeys,
      loadApiProxyStatus,
      loadCloudflaredStatus,
      () => checkForAppUpdate(true),
    ]);
  }, [
    initializeBackground,
    settingsLoaded,
    recoveryRequired,
    checkForAppUpdate,
    loadApiProxyKeys,
    loadApiProxySupportedModels,
    loadApiProxyStatus,
    loadCloudflaredStatus,
  ]);

  useEffect(() => {
    void initializeCodexUsage({ settingsLoaded: settingsLoaded && codexActive, recoveryRequired }, [
      () => refreshUsage(true, true, true, "startup"),
      () => refreshTokenUsage(true),
    ]);
  }, [codexActive, initializeCodexUsage, settingsLoaded, recoveryRequired, refreshTokenUsage, refreshUsage]);

  useEffect(() => {
    if (!mainWindowVisible) {
      return;
    }

    const updateTimer = window.setInterval(() => {
      void checkForAppUpdate(true);
    }, UPDATE_CHECK_MS);

    return () => {
      window.clearInterval(updateTimer);
    };
  }, [
    checkForAppUpdate,
    mainWindowVisible,
  ]);

  useEffect(() => {
    if (!mainWindowVisible || activeTab !== "settings") {
      return;
    }

    void loadInstalledEditorApps();
    void loadOpencodeDesktopAppInstalled();
  }, [
    activeTab,
    loadInstalledEditorApps,
    loadOpencodeDesktopAppInstalled,
    mainWindowVisible,
  ]);

  useEffect(() => {
    if (!mainWindowVisible || activeTab !== "analytics") {
      return;
    }

    let cancelled = false;
    void (async () => {
      const cached = await loadCostAnalytics(true);
      if (cancelled) {
        return;
      }
      const updatedAtMs = (cached?.updatedAt ?? 0) * 1000;
      const stale =
        !cached || Date.now() >= updatedAtMs + COST_ANALYTICS_STALE_MS;
      if (stale) {
        await refreshCostAnalytics(Boolean(cached));
      }
    })();

    return () => {
      cancelled = true;
    };
  }, [
    activeTab,
    loadCostAnalytics,
    mainWindowVisible,
    refreshCostAnalytics,
  ]);

  useEffect(() => {
    if (loading || loadedLocaleRef.current === locale) {
      return;
    }
    loadedLocaleRef.current = locale;
    void loadAccounts().catch((error: unknown) => {
      setNotice({ type: "error", message: localizeError(String(error)) });
    });
    void loadApiProxyStatus();
    void loadCloudflaredStatus();
  }, [
    loadAccounts,
    loadApiProxyStatus,
    loadCloudflaredStatus,
    loading,
    locale,
    localizeError,
  ]);

  useEffect(() => {
    setRemoteProxyStatusesRaw((current) => {
      const activeIds = new Set(
        settings.remoteServers.map((server) => server.id),
      );
      let changed = false;
      const next: Record<string, RemoteProxyStatus> = {};

      for (const [id, status] of Object.entries(current)) {
        if (activeIds.has(id)) {
          next[id] = status;
        } else {
          changed = true;
        }
      }

      return changed ? next : current;
    });
    setRemoteProxyLogs((current) => {
      const activeIds = new Set(
        settings.remoteServers.map((server) => server.id),
      );
      let changed = false;
      const next: Record<string, string> = {};

      for (const [id, logText] of Object.entries(current)) {
        if (activeIds.has(id)) {
          next[id] = logText;
        } else {
          changed = true;
        }
      }

      return changed ? next : current;
    });
  }, [settings.remoteServers]);

  useEffect(() => {
    if (loading || settings.remoteServers.length === 0) {
      return;
    }

    let cancelled = false;

    void Promise.all(
      settings.remoteServers.map(async (server) => {
        try {
          const status = await projectCommands.current.invoke<RemoteProxyStatus>(
            "get_remote_proxy_status",
            { server },
          );
          return [server.id, status] as const;
        } catch (error) {
          return [
            server.id,
            buildRemoteProxyFallback(server, String(error)),
          ] as const;
        }
      }),
    ).then((entries) => {
      if (cancelled) {
        return;
      }
      setRemoteProxyStatusesRaw((current) => ({
        ...current,
        ...Object.fromEntries(entries),
      }));
    });

    return () => {
      cancelled = true;
    };
  }, [loading, settings.remoteServers]);

  useEffect(() => {
    if (!mainWindowVisible || activeTab !== "proxy") {
      return;
    }

    void loadApiProxyStatus();
    if (!apiProxyStatus.running) {
      return;
    }
    const timer = setInterval(() => {
      void loadApiProxyStatus();
    }, API_PROXY_POLL_MS);

    return () => {
      clearInterval(timer);
    };
  }, [
    activeTab,
    apiProxyStatus.running,
    loadApiProxyStatus,
    mainWindowVisible,
  ]);

  useEffect(() => {
    if (
      !mainWindowVisible ||
      activeTab !== "proxy" ||
      apiProxyUsageClearing
    ) {
      return;
    }

    let cancelled = false;
    let timer: number | undefined;
    const refreshUsage = async (silent: boolean) => {
      await Promise.all([
        loadApiProxyUsageStats(apiProxyUsageRange, { silent }),
        loadApiProxyKeyLogs({ silent }),
      ]);
      if (cancelled || !apiProxyStatus.running) {
        return;
      }

      // 慢历史查询完成后再安排下一轮，避免 setInterval 让请求重叠并抢占初始 loading 状态。
      timer = window.setTimeout(() => {
        void refreshUsage(true);
      }, API_PROXY_USAGE_POLL_MS);
    };

    void refreshUsage(false);

    return () => {
      cancelled = true;
      if (timer !== undefined) {
        window.clearTimeout(timer);
      }
    };
  }, [
    activeTab,
    apiProxyStatus.running,
    apiProxyUsageClearing,
    apiProxyUsageRange,
    loadApiProxyKeyLogs,
    loadApiProxyUsageStats,
    mainWindowVisible,
  ]);

  useEffect(() => {
    if (!mainWindowVisible || activeTab !== "proxy") {
      return;
    }

    void loadCloudflaredStatus();
    if (!cloudflaredStatus.running) {
      return;
    }
    const timer = setInterval(() => {
      void loadCloudflaredStatus();
    }, CLOUDFLARED_POLL_MS);

    return () => {
      clearInterval(timer);
    };
  }, [
    activeTab,
    cloudflaredStatus.running,
    loadCloudflaredStatus,
    mainWindowVisible,
  ]);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;

    void listen<RemoteDeployProgress>("remote-deploy-progress", (event) => {
      if (!disposed) {
        setRemoteDeployProgress(event.payload);
      }
    })
      .then((fn) => {
        if (disposed) {
          void fn();
          return;
        }
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      if (unlisten) {
        void unlisten();
      }
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;

    void listen<CodexCostAnalyticsProgress>(
      "codex-cost-analytics-progress",
      (event) => {
        if (disposed) {
          return;
        }
        costAnalyticsLatestProgressRef.current = event.payload;
        if (costAnalyticsProgressVisibleRef.current) {
          setCostAnalyticsProgress(event.payload);
        }
      },
    )
      .then((fn) => {
        if (disposed) {
          void fn();
          return;
        }
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      if (costAnalyticsProgressClearTimerRef.current !== null) {
        window.clearTimeout(costAnalyticsProgressClearTimerRef.current);
        costAnalyticsProgressClearTimerRef.current = null;
      }
      if (unlisten) {
        void unlisten();
      }
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;

    void listen<OauthCallbackFinishedEvent>(
      "oauth-callback-finished",
      (event) => {
        if (disposed) {
          return;
        }

        setOauthWaitingForCallback(false);
        if (event.payload.result) {
          void applyImportResult(
            localizeImportResult(event.payload.result),
            copy.notices.oauthImportPrefix,
          );
          setReauthorizeAccount(null);
          return;
        }

        if (event.payload.error) {
          setNotice({
            type: "error",
            message: copy.notices.importFailedPlain(
              copy.notices.oauthImportPrefix,
              localizeError(event.payload.error),
            ),
          });
        }
      },
    )
      .then((fn) => {
        if (disposed) {
          void fn();
          return;
        }
        unlisten = fn;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      if (unlisten) {
        void unlisten();
      }
    };
  }, [applyImportResult, copy.notices, localizeError, localizeImportResult]);

  const onOpenAddDialog = useCallback(() => {
    setOauthWaitingForCallback(false);
    setReauthorizeAccount(null);
    setAddDialogOpen(true);
  }, []);

  const onPrepareOauthLogin = useCallback(async () => {
    setOauthWaitingForCallback(false);
    try {
      return await projectCommands.current.invoke<PreparedOauthLogin>("prepare_oauth_login", {
        accountId: reauthorizeAccount?.id ?? null,
      });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.oauthLinkPrepareFailed(
          localizeError(String(error)),
        ),
      });
      throw error;
    }
  }, [copy.notices, localizeError, reauthorizeAccount]);

  const onOpenOauthAuthorizationPage = useCallback(
    async (url: string) => {
      setOauthWaitingForCallback(true);
      try {
        await projectCommands.current.invoke<void>("open_authorization_url", { url, application: savedAuthorizationApp()?.path ?? null });
      } catch (error) {
        setOauthWaitingForCallback(false);
        setNotice({
          type: "error",
          message: copy.notices.openExternalFailed(
            localizeError(String(error)),
          ),
        });
      }
    },
    [copy.notices, localizeError],
  );

  const onCancelOauthLogin = useCallback(async () => {
    setOauthWaitingForCallback(false);
    try {
      await projectCommands.current.invoke<void>("cancel_oauth_login");
    } catch {
      // Ignore cancel failures so closing the dialog stays responsive.
    }
  }, []);

  const onCloseAddDialog = useCallback(() => {
    if (importingAccounts) {
      return;
    }

    if (!oauthWaitingForCallback) {
      void onCancelOauthLogin();
    }
    setAddDialogOpen(false);
    setReauthorizeAccount(null);
  }, [importingAccounts, oauthWaitingForCallback, onCancelOauthLogin]);

  const onReauthorizeAccount = useCallback((account: AccountSummary) => {
    setOauthWaitingForCallback(false);
    setReauthorizeAccount(account);
    setAddDialogOpen(true);
  }, []);

  const onImportCurrentAuth = useCallback(async () => {
    if (importingAccounts) {
      return;
    }

    setImportingAccounts(true);
    try {
      await projectCommands.current.invoke<AccountSummary>("import_current_auth_account", {
        label: null,
      });
      await refreshUsage(true, false, false, "account-import");
      await loadAccounts();
      void remoteProxyAutoRedeployRef.current();
      setAddDialogOpen(false);
      setNotice({
        type: "ok",
        message: copy.notices.currentAccountImportSuccess,
      });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.currentAccountImportFailed(
          localizeError(String(error)),
        ),
      });
    } finally {
      setImportingAccounts(false);
    }
  }, [
    copy.notices,
    importingAccounts,
    loadAccounts,
    localizeError,
    refreshUsage,
  ]);

  const onImportAuthFiles = useCallback(
    async (items: AuthJsonImportInput[]) => {
      if (items.length === 0) {
        setNotice({ type: "error", message: copy.notices.importFilesRequired });
        return;
      }

      setImportingAccounts(true);
      try {
        const result = await projectCommands.current.invoke<ImportAccountsResult>(
          "import_auth_json_accounts",
          {
            items,
          },
        );
        await applyImportResult(
          localizeImportResult(result),
          copy.notices.fileImportPrefix,
        );
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.importFailedPlain(
            copy.notices.fileImportPrefix,
            localizeError(String(error)),
          ),
        });
      } finally {
        setImportingAccounts(false);
      }
    },
    [applyImportResult, copy.notices, localizeError, localizeImportResult],
  );

  const onCreateApiAccount = useCallback(
    async (input: CreateApiAccountInput) => {
      setImportingAccounts(true);
      try {
        await projectCommands.current.invoke<AccountSummary>("create_api_account", { input });
        await loadAccounts();
        void remoteProxyAutoRedeployRef.current();
        setAddDialogOpen(false);
        setNotice({
          type: "ok",
          message: copy.notices.apiAccountCreated(input.label),
        });
      } catch (error) {
        const message = localizeError(String(error));
        setNotice({
          type: "error",
          message: copy.notices.apiAccountCreateFailed(message),
        });
        throw new Error(message);
      } finally {
        setImportingAccounts(false);
      }
    },
    [copy.notices, loadAccounts, localizeError],
  );

  const onTestApiAccountConnection = useCallback(
    async (input: TestApiAccountConnectionInput) => {
      try {
        return await projectCommands.current.invoke<TestApiAccountConnectionResult>(
          "test_api_account_connection",
          {
            input,
          },
        );
      } catch (error) {
        throw new Error(localizeError(String(error)));
      }
    },
    [localizeError],
  );

  const onCompleteOauthCallbackLogin = useCallback(
    async (callbackUrl: string) => {
      setOauthWaitingForCallback(false);
      setImportingAccounts(true);
      try {
        const result = await projectCommands.current.invoke<ImportAccountsResult>(
          "complete_oauth_callback_login",
          {
            callbackUrl,
          },
        );
        await applyImportResult(
          localizeImportResult(result),
          copy.notices.oauthImportPrefix,
        );
        setReauthorizeAccount(null);
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.importFailedPlain(
            copy.notices.oauthImportPrefix,
            localizeError(String(error)),
          ),
        });
        throw error;
      } finally {
        setImportingAccounts(false);
      }
    },
    [
      applyImportResult,
      copy.notices,
      localizeError,
      localizeImportResult,
      setOauthWaitingForCallback,
    ],
  );

  const onExportAccounts = useCallback(
    async (account?: AccountSummary) => {
      if (exportingAccounts) {
        return;
      }

      setExportingAccounts(true);
      try {
        const exportedPath = await projectCommands.current.invoke<string | null>(
          "export_accounts_zip",
          {
            accountKey: account?.accountKey ?? null,
          },
        );
        if (exportedPath) {
          setNotice({ type: "ok", message: copy.notices.accountsExported });
        }
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.accountsExportFailed(
            localizeError(String(error)),
          ),
        });
      } finally {
        setExportingAccounts(false);
      }
    },
    [copy.notices, exportingAccounts, localizeError],
  );

  const onStartApiProxy = useCallback(
    async (port?: number | null) => {
      if (startingApiProxy || apiProxyStatus.running) {
        return;
      }

      setStartingApiProxy(true);
      try {
        const status = await projectCommands.current.invoke<ApiProxyStatus>("start_api_proxy", {
          port: port ?? null,
        });
        setApiProxyStatus(localizeApiProxyStatus(status));
        const target = status.port
          ? `127.0.0.1:${status.port}`
          : copy.notices.proxyLocalTargetFallback;
        setNotice({ type: "ok", message: copy.notices.proxyStarted(target) });
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.proxyStartFailed(localizeError(String(error))),
        });
      } finally {
        setStartingApiProxy(false);
      }
    },
    [
      apiProxyStatus.running,
      copy.notices,
      localizeApiProxyStatus,
      localizeError,
      startingApiProxy,
    ],
  );

  const onStopApiProxy = useCallback(async () => {
    if (stoppingApiProxy || !apiProxyStatus.running) {
      return;
    }

    setStoppingApiProxy(true);
    try {
      const status = await projectCommands.current.invoke<ApiProxyStatus>("stop_api_proxy");
      setApiProxyStatus(localizeApiProxyStatus(status));
      setNotice({ type: "ok", message: copy.notices.proxyStopped });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.proxyStopFailed(localizeError(String(error))),
      });
    } finally {
      setStoppingApiProxy(false);
    }
  }, [
    apiProxyStatus.running,
    copy.notices,
    localizeApiProxyStatus,
    localizeError,
    stoppingApiProxy,
  ]);

  const onRefreshApiProxyKey = useCallback(async () => {
    if (refreshingApiProxyKey) {
      return;
    }

    setRefreshingApiProxyKey(true);
    try {
      const status = await projectCommands.current.invoke<ApiProxyStatus>("refresh_api_proxy_key");
      setApiProxyStatus(localizeApiProxyStatus(status));
      await loadApiProxyKeys();
      setNotice({ type: "ok", message: copy.notices.proxyKeyRefreshed });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.proxyKeyRefreshFailed(
          localizeError(String(error)),
        ),
      });
    } finally {
      setRefreshingApiProxyKey(false);
    }
  }, [
    copy.notices,
    loadApiProxyKeys,
    localizeApiProxyStatus,
    localizeError,
    refreshingApiProxyKey,
  ]);

  const onBindCodexToApiProxy = useCallback(async () => {
    if (bindingCodexProxy || !apiProxyStatus.running) {
      return;
    }

    setBindingCodexProxy(true);
    try {
      const status = await projectCommands.current.invoke<ApiProxyStatus>("bind_codex_to_api_proxy");
      setApiProxyStatus(localizeApiProxyStatus(status));
      setNotice({ type: "ok", message: copy.notices.codexProxyBound });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.codexProxyBindFailed(
          localizeError(String(error)),
        ),
      });
    } finally {
      setBindingCodexProxy(false);
    }
  }, [
    apiProxyStatus.running,
    bindingCodexProxy,
    copy.notices,
    localizeApiProxyStatus,
    localizeError,
  ]);

  const onRestoreCodexProxyBinding = useCallback(async () => {
    if (restoringCodexProxy || !apiProxyStatus.codexProxyRestoreAvailable) {
      return;
    }

    setRestoringCodexProxy(true);
    try {
      const status = await projectCommands.current.invoke<ApiProxyStatus>(
        "restore_codex_proxy_binding",
      );
      setApiProxyStatus(localizeApiProxyStatus(status));
      setNotice({ type: "ok", message: copy.notices.codexProxyRestored });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.codexProxyRestoreFailed(
          localizeError(String(error)),
        ),
      });
    } finally {
      setRestoringCodexProxy(false);
    }
  }, [
    apiProxyStatus.codexProxyRestoreAvailable,
    copy.notices,
    localizeApiProxyStatus,
    localizeError,
    restoringCodexProxy,
  ]);

  const replaceApiProxyKeys = useCallback(
    async (keys: ApiProxyKey[]) => {
      setApiProxyKeys(Array.isArray(keys) ? keys : []);
      await loadApiProxyStatus();
      await loadApiProxyKeyLogs({ silent: true });
    },
    [loadApiProxyKeyLogs, loadApiProxyStatus],
  );

  const onCreateApiProxyKey = useCallback(
    async (input: CreateApiProxyKeyInput) => {
      if (savingApiProxyKey) {
        return;
      }
      setSavingApiProxyKey(true);
      try {
        const keys = await projectCommands.current.invoke<ApiProxyKey[]>("create_api_proxy_key", {
          input,
        });
        await replaceApiProxyKeys(keys);
      } catch (error) {
        setNotice({ type: "error", message: localizeError(String(error)) });
        throw error;
      } finally {
        setSavingApiProxyKey(false);
      }
    },
    [localizeError, replaceApiProxyKeys, savingApiProxyKey],
  );

  const onUpdateApiProxyKey = useCallback(
    async (input: UpdateApiProxyKeyInput) => {
      if (savingApiProxyKey) {
        return;
      }
      setSavingApiProxyKey(true);
      try {
        const keys = await projectCommands.current.invoke<ApiProxyKey[]>("update_api_proxy_key", {
          input,
        });
        await replaceApiProxyKeys(keys);
      } catch (error) {
        setNotice({ type: "error", message: localizeError(String(error)) });
        throw error;
      } finally {
        setSavingApiProxyKey(false);
      }
    },
    [localizeError, replaceApiProxyKeys, savingApiProxyKey],
  );

  const onDeleteApiProxyKey = useCallback(
    async (id: string) => {
      if (savingApiProxyKey) {
        return;
      }
      setSavingApiProxyKey(true);
      try {
        const keys = await projectCommands.current.invoke<ApiProxyKey[]>("delete_api_proxy_key", {
          id,
        });
        await replaceApiProxyKeys(keys);
      } catch (error) {
        setNotice({ type: "error", message: localizeError(String(error)) });
        throw error;
      } finally {
        setSavingApiProxyKey(false);
      }
    },
    [localizeError, replaceApiProxyKeys, savingApiProxyKey],
  );

  const onRegenerateApiProxyKey = useCallback(
    async (id: string) => {
      if (savingApiProxyKey) {
        return;
      }
      setSavingApiProxyKey(true);
      try {
        const keys = await projectCommands.current.invoke<ApiProxyKey[]>("regenerate_api_proxy_key", {
          id,
        });
        await replaceApiProxyKeys(keys);
      } catch (error) {
        setNotice({ type: "error", message: localizeError(String(error)) });
        throw error;
      } finally {
        setSavingApiProxyKey(false);
      }
    },
    [localizeError, replaceApiProxyKeys, savingApiProxyKey],
  );

  const onSelectApiProxyUsageRange = useCallback(
    (range: ApiProxyUsageRange) => {
      if (range === apiProxyUsageRange) {
        return;
      }
      setApiProxyUsageRange(range);
    },
    [apiProxyUsageRange],
  );

  const onSelectApiProxyUsageMetric = useCallback(
    (metric: ApiProxyUsageMetric) => {
      if (metric === apiProxyUsageMetric) {
        return;
      }
      setApiProxyUsageMetric(metric);
    },
    [apiProxyUsageMetric],
  );

  const onExportApiProxyUsage = useCallback(
    async (keyId: string | null) => {
      if (apiProxyUsageExporting || apiProxyUsageClearing) {
        return;
      }

      setApiProxyUsageExporting(true);
      try {
        const exportPath = await projectCommands.current.invoke<string | null>("export_api_proxy_usage", {
          rangeSeconds: API_PROXY_USAGE_RANGE_SECONDS[apiProxyUsageRange],
          keyId,
        });
        if (exportPath) {
          setNotice({ type: "ok", message: copy.notices.apiProxyUsageExported });
        }
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.apiProxyUsageExportFailed(localizeError(String(error))),
        });
      } finally {
        setApiProxyUsageExporting(false);
      }
    },
    [
      apiProxyUsageExporting,
      apiProxyUsageClearing,
      apiProxyUsageRange,
      copy.notices,
      localizeError,
    ],
  );

  const onClearApiProxyUsageStats = useCallback(async () => {
    if (apiProxyUsageClearing || apiProxyUsageExporting) {
      return;
    }

    setApiProxyUsageClearing(true);
    try {
      await projectCommands.current.invoke("clear_api_proxy_usage_stats");
      setNotice({ type: "ok", message: copy.notices.apiProxyUsageCleared });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.apiProxyUsageClearFailed(
          localizeError(String(error)),
        ),
      });
    } finally {
      setApiProxyUsageClearing(false);
    }
  }, [
    apiProxyUsageClearing,
    apiProxyUsageExporting,
    copy.notices,
    localizeError,
  ]);

  const ensureRemoteLocalDependency = useCallback(
    async (server: RemoteServerConfig) => {
      if (server.authMode !== "password") {
        return true;
      }
      if (installingDependencyName) {
        return false;
      }

      try {
        const available = await projectCommands.current.invoke<boolean>("is_sshpass_available");
        if (available) {
          return true;
        }

        setInstallingDependencyName("sshpass");
        setInstallingDependencyTargetId(server.id);
        setNotice({
          type: "info",
          message: copy.notices.installingDependency("sshpass"),
        });
        await projectCommands.current.invoke("install_sshpass");
        setNotice({
          type: "ok",
          message: copy.notices.dependencyInstalled("sshpass"),
        });
        return true;
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.dependencyInstallFailed(
            "sshpass",
            localizeError(String(error)),
          ),
        });
        return false;
      } finally {
        setInstallingDependencyName(null);
        setInstallingDependencyTargetId(null);
      }
    },
    [copy.notices, installingDependencyName, localizeError],
  );

  const onRefreshRemoteProxyStatus = useCallback(
    async (server: RemoteServerConfig) => {
      if (refreshingRemoteProxyId === server.id) {
        return;
      }

      if (!(await ensureRemoteLocalDependency(server))) {
        return;
      }

      setRefreshingRemoteProxyId(server.id);
      try {
        const status = await projectCommands.current.invoke<RemoteProxyStatus>(
          "get_remote_proxy_status",
          { server },
        );
        setRemoteProxyStatusesRaw((current) => ({
          ...current,
          [server.id]: status,
        }));
      } catch (error) {
        setRemoteProxyStatusesRaw((current) => ({
          ...current,
          [server.id]: buildRemoteProxyFallback(server, String(error)),
        }));
        setNotice({
          type: "error",
          message: copy.notices.remoteStatusFailed(
            server.label,
            localizeError(String(error)),
          ),
        });
      } finally {
        setRefreshingRemoteProxyId(null);
      }
    },
    [
      copy.notices,
      ensureRemoteLocalDependency,
      localizeError,
      refreshingRemoteProxyId,
    ],
  );

  const onDeployRemoteProxy = useCallback(
    async (server: RemoteServerConfig) => {
      if (deployingRemoteProxyId === server.id) {
        return;
      }

      setRemoteDeployProgress({
        serverId: server.id,
        label: server.label,
        stage: "validating",
        progress: 6,
        detail: null,
      });

      if (!(await ensureRemoteLocalDependency(server))) {
        setRemoteDeployProgress((current) =>
          current?.serverId === server.id ? null : current,
        );
        return;
      }

      setDeployingRemoteProxyId(server.id);
      try {
        const status = await projectCommands.current.invoke<RemoteProxyStatus>("deploy_remote_proxy", {
          input: {
            server,
          },
        });
        setRemoteProxyStatusesRaw((current) => ({
          ...current,
          [server.id]: status,
        }));
        setNotice({
          type: "ok",
          message: copy.notices.remoteProxyDeployed(server.label),
        });
      } catch (error) {
        setRemoteProxyStatusesRaw((current) => ({
          ...current,
          [server.id]: buildRemoteProxyFallback(server, String(error)),
        }));
        setNotice({
          type: "error",
          message: copy.notices.remoteProxyDeployFailed(
            server.label,
            localizeError(String(error)),
          ),
        });
      } finally {
        setRemoteDeployProgress((current) =>
          current?.serverId === server.id ? null : current,
        );
        setDeployingRemoteProxyId(null);
      }
    },
    [
      copy.notices,
      deployingRemoteProxyId,
      ensureRemoteLocalDependency,
      localizeError,
    ],
  );

  async function redeployDeployedRemoteProxiesAfterAccountChange() {
    if (remoteProxyAutoRedeployInFlightRef.current || deployingRemoteProxyId !== null) {
      return;
    }

    const statuses = remoteProxyStatusesRawRef.current;
    const deployedServers = settingsRef.current.remoteServers.filter((server) => {
      const status = statuses[server.id];
      return Boolean(
        status?.installed ||
          status?.serviceInstalled ||
          status?.running ||
          status?.enabled,
      );
    });
    if (deployedServers.length === 0) {
      return;
    }

    remoteProxyAutoRedeployInFlightRef.current = true;
    const failures: Array<{ server: RemoteServerConfig; error: string }> = [];
    try {
      // 远程实例包含账号快照，账号增删改切换后必须串行重部署，避免远端继续使用旧授权。
      for (const server of deployedServers) {
        if (!(await ensureRemoteLocalDependency(server))) {
          continue;
        }
        setDeployingRemoteProxyId(server.id);
        setRemoteDeployProgress({
          serverId: server.id,
          label: server.label,
          stage: "validating",
          progress: 6,
          detail: null,
        });
        try {
          const status = await projectCommands.current.invoke<RemoteProxyStatus>("deploy_remote_proxy", {
            input: { server },
          });
          setRemoteProxyStatusesRaw((current) => ({
            ...current,
            [server.id]: status,
          }));
        } catch (error) {
          const rawError = String(error);
          failures.push({ server, error: rawError });
          setRemoteProxyStatusesRaw((current) => ({
            ...current,
            [server.id]: buildRemoteProxyFallback(server, rawError),
          }));
        } finally {
          setRemoteDeployProgress((current) =>
            current?.serverId === server.id ? null : current,
          );
          setDeployingRemoteProxyId((current) =>
            current === server.id ? null : current,
          );
        }
      }
    } finally {
      remoteProxyAutoRedeployInFlightRef.current = false;
    }

    if (failures.length > 0) {
      const first = failures[0];
      setNotice({
        type: "error",
        message: copy.notices.remoteProxyDeployFailed(
          first.server.label,
          localizeError(first.error),
        ),
      });
    }
  }
  remoteProxyAutoRedeployRef.current =
    redeployDeployedRemoteProxiesAfterAccountChange;

  const onStartRemoteProxy = useCallback(
    async (server: RemoteServerConfig) => {
      if (startingRemoteProxyId === server.id) {
        return;
      }

      if (!(await ensureRemoteLocalDependency(server))) {
        return;
      }

      setStartingRemoteProxyId(server.id);
      try {
        const status = await projectCommands.current.invoke<RemoteProxyStatus>("start_remote_proxy", {
          server,
        });
        setRemoteProxyStatusesRaw((current) => ({
          ...current,
          [server.id]: status,
        }));
        setNotice({
          type: "ok",
          message: copy.notices.remoteProxyStarted(server.label),
        });
      } catch (error) {
        setRemoteProxyStatusesRaw((current) => ({
          ...current,
          [server.id]: buildRemoteProxyFallback(server, String(error)),
        }));
        setNotice({
          type: "error",
          message: copy.notices.remoteProxyStartFailed(
            server.label,
            localizeError(String(error)),
          ),
        });
      } finally {
        setStartingRemoteProxyId(null);
      }
    },
    [
      copy.notices,
      ensureRemoteLocalDependency,
      localizeError,
      startingRemoteProxyId,
    ],
  );

  const onStopRemoteProxy = useCallback(
    async (server: RemoteServerConfig) => {
      if (stoppingRemoteProxyId === server.id) {
        return;
      }

      if (!(await ensureRemoteLocalDependency(server))) {
        return;
      }

      setStoppingRemoteProxyId(server.id);
      try {
        const status = await projectCommands.current.invoke<RemoteProxyStatus>("stop_remote_proxy", {
          server,
        });
        setRemoteProxyStatusesRaw((current) => ({
          ...current,
          [server.id]: status,
        }));
        setNotice({
          type: "ok",
          message: copy.notices.remoteProxyStopped(server.label),
        });
      } catch (error) {
        setRemoteProxyStatusesRaw((current) => ({
          ...current,
          [server.id]: buildRemoteProxyFallback(server, String(error)),
        }));
        setNotice({
          type: "error",
          message: copy.notices.remoteProxyStopFailed(
            server.label,
            localizeError(String(error)),
          ),
        });
      } finally {
        setStoppingRemoteProxyId(null);
      }
    },
    [
      copy.notices,
      ensureRemoteLocalDependency,
      localizeError,
      stoppingRemoteProxyId,
    ],
  );

  const onReadRemoteProxyLogs = useCallback(
    async (server: RemoteServerConfig) => {
      if (readingRemoteLogsId === server.id) {
        return;
      }

      if (!(await ensureRemoteLocalDependency(server))) {
        return;
      }

      setReadingRemoteLogsId(server.id);
      try {
        const output = await projectCommands.current.invoke<string>("read_remote_proxy_logs", {
          server,
          lines: 120,
        });
        setRemoteProxyLogs((current) => ({
          ...current,
          [server.id]: output.trim(),
        }));
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.remoteLogsFailed(
            server.label,
            localizeError(String(error)),
          ),
        });
      } finally {
        setReadingRemoteLogsId(null);
      }
    },
    [
      copy.notices,
      ensureRemoteLocalDependency,
      localizeError,
      readingRemoteLogsId,
    ],
  );

  const onPickLocalIdentityFile = useCallback(async () => {
    try {
      return await projectCommands.current.invoke<string | null>("pick_local_identity_file");
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.pickIdentityFileFailed(
          localizeError(String(error)),
        ),
      });
      return null;
    }
  }, [copy.notices, localizeError]);

  const onInstallCloudflared = useCallback(async () => {
    if (installingCloudflared) {
      return;
    }

    setInstallingCloudflared(true);
    try {
      const status = await projectCommands.current.invoke<CloudflaredStatus>("install_cloudflared");
      setCloudflaredStatus(localizeCloudflaredStatus(status));
      setNotice({ type: "ok", message: copy.notices.cloudflaredInstalled });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.cloudflaredInstallFailed(
          localizeError(String(error)),
        ),
      });
    } finally {
      setInstallingCloudflared(false);
    }
  }, [
    copy.notices,
    installingCloudflared,
    localizeCloudflaredStatus,
    localizeError,
  ]);

  const onStartCloudflared = useCallback(
    async (input: StartCloudflaredTunnelInput) => {
      if (startingCloudflared || cloudflaredStatus.running) {
        return;
      }

      setStartingCloudflared(true);
      try {
        const status = await projectCommands.current.invoke<CloudflaredStatus>(
          "start_cloudflared_tunnel",
          { input },
        );
        setCloudflaredStatus(localizeCloudflaredStatus(status));
        const target =
          status.publicUrl ?? copy.notices.cloudflaredPublicUrlFallback;
        setNotice({
          type: "ok",
          message: copy.notices.cloudflaredStarted(target),
        });
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.cloudflaredStartFailed(
            localizeError(String(error)),
          ),
        });
      } finally {
        setStartingCloudflared(false);
      }
    },
    [
      cloudflaredStatus.running,
      copy.notices,
      localizeCloudflaredStatus,
      localizeError,
      startingCloudflared,
    ],
  );

  const onStopCloudflared = useCallback(async () => {
    if (stoppingCloudflared || !cloudflaredStatus.running) {
      return;
    }

    setStoppingCloudflared(true);
    try {
      const status = await projectCommands.current.invoke<CloudflaredStatus>("stop_cloudflared_tunnel");
      setCloudflaredStatus(localizeCloudflaredStatus(status));
      setNotice({ type: "ok", message: copy.notices.cloudflaredStopped });
    } catch (error) {
      setNotice({
        type: "error",
        message: copy.notices.cloudflaredStopFailed(
          localizeError(String(error)),
        ),
      });
    } finally {
      setStoppingCloudflared(false);
    }
  }, [
    cloudflaredStatus.running,
    copy.notices,
    localizeCloudflaredStatus,
    localizeError,
    stoppingCloudflared,
  ]);

  const onRenameAccountLabel = useCallback(
    async (account: AccountSummary, label: string): Promise<boolean> => {
      const normalizedLabel = label.trim();
      if (!normalizedLabel) {
        return false;
      }
      if (normalizedLabel === account.label.trim()) {
        return true;
      }
      if (renamingAccountId === account.accountKey) {
        return false;
      }

      setRenamingAccountId(account.accountKey);
      try {
        const resolvedLabel = await projectCommands.current.invoke<string>("update_account_label", {
          accountKey: account.accountKey,
          label: normalizedLabel,
        });
        setAccounts((prev) =>
          prev.map((item) =>
            item.accountKey === account.accountKey
              ? {
                  ...item,
                  label: resolvedLabel,
                }
              : item,
          ),
        );
        setApiProxyStatus((prev) =>
          prev.activeAccountKey === account.accountKey
            ? {
                ...prev,
                activeAccountLabel: resolvedLabel,
              }
            : prev,
        );
        setNotice({
          type: "ok",
          message: copy.notices.accountAliasUpdated(resolvedLabel),
        });
        return true;
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.accountAliasUpdateFailed(
            localizeError(String(error)),
          ),
        });
        return false;
      } finally {
        setRenamingAccountId((current) =>
          current === account.accountKey ? null : current,
        );
      }
    },
    [copy.notices, localizeError, renamingAccountId],
  );

  const onToggleAccountApiProxy = useCallback(
    async (account: AccountSummary, enabled: boolean): Promise<boolean> => {
      const previousEnabled = account.apiProxyEnabled;
      setAccounts((prev) =>
        prev.map((item) =>
          item.accountKey === account.accountKey
            ? {
                ...item,
                apiProxyEnabled: enabled,
              }
            : item,
        ),
      );

      try {
        const resolvedEnabled = await projectCommands.current.invoke<boolean>(
          "update_account_api_proxy_enabled",
          {
            accountKey: account.accountKey,
            enabled,
          },
        );
        setAccounts((prev) =>
          prev.map((item) =>
            item.accountKey === account.accountKey
              ? {
                  ...item,
                  apiProxyEnabled: resolvedEnabled,
                }
              : item,
          ),
        );
        if (!resolvedEnabled) {
          setApiProxyStatus((prev) =>
            prev.activeAccountKey === account.accountKey
              ? {
                  ...prev,
                  activeAccountKey: null,
                  activeAccountId: null,
                  activeAccountLabel: null,
                }
              : prev,
          );
        }
        setNotice({
          type: "ok",
          message: resolvedEnabled
            ? copy.notices.accountApiProxyEnabled(account.label)
            : copy.notices.accountApiProxyDisabled(account.label),
        });
        return true;
      } catch (error) {
        setAccounts((prev) =>
          prev.map((item) =>
            item.accountKey === account.accountKey
              ? {
                  ...item,
                  apiProxyEnabled: previousEnabled,
                }
              : item,
          ),
        );
        setNotice({
          type: "error",
          message: copy.notices.accountApiProxyToggleFailed(
            localizeError(String(error)),
          ),
        });
        return false;
      }
    },
    [copy.notices, localizeError],
  );

  const onDelete = useCallback(
    async (account: AccountSummary) => {
      setDeleteCandidate(account);
      setNotice({
        type: "info",
        message: copy.notices.deleteConfirm(account.label),
      });
    },
    [copy.notices],
  );

  const onWarmupAccount = useCallback(
    async (account: AccountSummary) => {
      if (authBusy || account.sourceKind === "relay") {
        return false;
      }
      setWarmingAccountId(account.id);
      try {
        const result = await projectCommands.current.invoke<AccountWarmupResult>("warmup_account", {
          id: account.id,
        });
        applyAccounts(result.accounts);
        const message =
          result.status === "requestSent"
            ? copy.notices.accountWarmupRequestSent
            : result.status === "activated"
            ? copy.notices.accountWarmupActivated
            : result.status === "alreadyActive"
              ? copy.notices.accountWarmupAlreadyActive
              : result.status === "exhausted"
                ? copy.notices.accountWarmupExhausted
                : copy.notices.accountWarmupRecentlyAttempted;
        setNotice({
          type: result.status === "activated" ? "ok" : "info",
          message,
        });
        return result.status === "activated";
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.accountWarmupFailed(localizeError(String(error))),
        });
        return false;
      } finally {
        setWarmingAccountId(null);
      }
    },
    [applyAccounts, authBusy, copy.notices, localizeError],
  );

  const onCancelDelete = useCallback(() => {
    if (deletingAccountId !== null) {
      return;
    }
    setDeleteCandidate(null);
  }, [deletingAccountId]);

  const onConfirmDelete = useCallback(
    async () => {
      if (!deleteCandidate || deletingAccountId !== null) {
        return;
      }

      const account = deleteCandidate;
      setDeletingAccountId(account.id);
      try {
        await projectCommands.current.invoke<void>("delete_account", { id: account.id });
        setAccounts((prev) => prev.filter((item) => item.id !== account.id));
        void remoteProxyAutoRedeployRef.current();
        setDeleteCandidate(null);
        setNotice({ type: "ok", message: copy.notices.accountDeleted });
      } catch (error) {
        setNotice({
          type: "error",
          message: copy.notices.deleteFailed(localizeError(String(error))),
        });
      } finally {
        setDeletingAccountId(null);
      }
    },
    [copy.notices, deleteCandidate, deletingAccountId, localizeError],
  );

  const onSwitch = useCallback(
    async (account: AccountSummary) => {
      if (
        recoveryRequired ||
        switchInFlightRef.current ||
        importingAccounts ||
        oauthWaitingForCallback
      ) {
        return false;
      }

      switchInFlightRef.current = true;
      setSwitchingId(account.id);
      try {
        const result = await switchLocalProjects({
          preserve: settings.preserveLocalProjects,
          sourceKind: account.sourceKind,
          preview: () => projectCommands.current.invoke<LocalProjectSwitchPreview>("preview_local_project_switch", { id: account.id }),
          confirm: (preview) => requestLocalProjectMerge({ label: account.label, preview }),
          switchAccount: (preservationArgs) => projectCommands.current.invoke<SwitchAccountResult>(
            "switch_account_and_launch",
            {
              id: account.id,
              workspacePath: null,
              launchCodex: settings.launchCodexAfterSwitch,
              restartEditorsOnSwitch: settings.restartEditorsOnSwitch,
              restartEditorTargets: settings.restartEditorTargets,
              ...preservationArgs,
            },
          ),
        });
        if (!result) return false;
        // Pending means post-launch verification is incomplete, not that a
        // transaction journal needs recovery. The command gate handles an
        // actual RECOVERY_REQUIRED error independently when reloading.
        await loadAccounts();

        if (result.noOp) {
          // 兼容后端判定出的同账号 no-op，只刷新状态并提示当前账号。
          const noOpNotice: Notice = result.providerSyncError
            ? { type: "error", message: copy.notices.providerSyncFailed(
                copy.notices.accountAlreadyCurrent,
                localizeError(result.providerSyncError),
              ) }
            : { type: "info", message: copy.notices.accountAlreadyCurrent };
          setNotice(appendLocalProjectNotice(noOpNotice, result.localProjectPreservation, copy.localProjects));
          return false;
        }

        if (result.localProjectPreservation?.status !== "pending") void remoteProxyAutoRedeployRef.current();

        let baseNotice: Notice;
        if (!settings.launchCodexAfterSwitch) {
          baseNotice = { type: "ok", message: copy.notices.switchedOnly };
        } else if (result.usedFallbackCli) {
          baseNotice = {
            type: "info",
            message: copy.notices.switchedAndLaunchByCli,
          };
        } else {
          baseNotice = {
            type: "ok",
            message: copy.notices.switchedAndLaunching,
          };
        }

        const switchNotice = composeLocalProjectSwitchNotice(
          baseNotice,
          result.localProjectPreservation,
          copy.localProjects,
          (baseNotice) => {
            if (settings.syncOpencodeOpenaiAuth) {
              if (result.opencodeSyncError) {
                baseNotice = {
                  type: "error",
                  message: copy.notices.opencodeSyncFailed(
                    baseNotice.message,
                    localizeError(result.opencodeSyncError),
                  ),
                };
              } else if (result.opencodeSynced) {
                baseNotice = {
                  ...baseNotice,
                  message: copy.notices.opencodeSynced(baseNotice.message),
                };
              }

              if (settings.restartOpencodeDesktopOnSwitch) {
                if (result.opencodeDesktopRestartError) {
                  baseNotice = {
                    type: "error",
                    message: copy.notices.opencodeDesktopRestartFailed(
                      baseNotice.message,
                      localizeError(result.opencodeDesktopRestartError),
                    ),
                  };
                } else if (result.opencodeDesktopRestarted) {
                  baseNotice = {
                    ...baseNotice,
                    message: copy.notices.opencodeDesktopRestarted(
                      baseNotice.message,
                    ),
                  };
                }
              }
            }

            if (settings.restartEditorsOnSwitch) {
              if (result.editorRestartError) {
                baseNotice = {
                  type: "error",
                  message: copy.notices.editorRestartFailed(
                    baseNotice.message,
                    localizeError(result.editorRestartError),
                  ),
                };
              } else if (result.restartedEditorApps.length > 0) {
                const restartedLabels = result.restartedEditorApps
                  .map((id) => copy.editorAppLabels[id] ?? id)
                  .join(" / ");
                baseNotice = {
                  ...baseNotice,
                  message: copy.notices.editorsRestarted(
                    baseNotice.message,
                    restartedLabels,
                  ),
                };
              } else {
                baseNotice = {
                  ...baseNotice,
                  message: copy.notices.noEditorRestarted(baseNotice.message),
                };
              }
            }

            if (result.providerSyncError) {
              baseNotice = {
                type: "error",
                message: copy.notices.providerSyncFailed(
                  baseNotice.message,
                  localizeError(result.providerSyncError),
                ),
              };
            }
            return baseNotice;
          },
        );

        setNotice(switchNotice);
        return result.localProjectPreservation?.status !== "pending";
      } catch (error) {
        try {
          await loadAccounts();
        } catch {
          // 切换失败时后端可能已写入停刷状态，尽量刷新；刷新失败仍保留原错误提示。
        }
        setNotice({
          type: "error",
          message: copy.notices.switchFailed(localizeError(String(error))),
        });
        return false;
      } finally {
        switchInFlightRef.current = false;
        setSwitchingId(null);
      }
    },
    [
      copy.editorAppLabels,
      copy.notices,
      copy.localProjects,
      recoveryRequired,
      switchLocalProjects,
      requestLocalProjectMerge,
      settings.preserveLocalProjects,
      importingAccounts,
      loadAccounts,
      localizeError,
      oauthWaitingForCallback,
      settings.launchCodexAfterSwitch,
      settings.syncOpencodeOpenaiAuth,
      settings.restartOpencodeDesktopOnSwitch,
      settings.restartEditorsOnSwitch,
      settings.restartEditorTargets,
    ],
  );

  const onSmartSwitch = useCallback(async () => {
    if (authBusy) {
      return;
    }

    const target = pickBestSmartSwitchAccount(
      sortedAccounts,
      settings.smartSwitchIncludeApi,
    );
    if (!target) {
      setNotice({ type: "info", message: copy.notices.smartSwitchNoTarget });
      return;
    }
    if (target.isCurrent) {
      setNotice({
        type: "info",
        message: copy.notices.smartSwitchAlreadyBest,
      });
      return;
    }

    await onSwitch(target);
  }, [
    copy.notices,
    authBusy,
    onSwitch,
    settings.smartSwitchIncludeApi,
    sortedAccounts,
  ]);

  const onUpdateRemoteServers = useCallback(
    async (remoteServers: RemoteServerConfig[]) => {
      await updateSettings(
        { remoteServers },
        { silent: true, keepInteractive: true },
      );
    },
    [updateSettings],
  );

  const apiAccountEditor = useApiAccountEditor(async () => {
    await loadAccounts();
    void remoteProxyAutoRedeployRef.current();
  }, { invokeCommand: projectCommands.current.invoke, localizeError });

  return {
    accounts: sortedAccounts,
    recoveryRequired,
    recoveringLocalProjects,
    onRecoverLocalProjects,
    localProjectMergeRequest,
    answerLocalProjectMerge,
    localProjectRecoveryConfirmation,
    answerLocalProjectRecovery,
    apiAccountEditor,
    tokenUsage,
    tokenUsageError,
    costAnalytics,
    costAnalyticsError,
    mainWindowVisible,
    loading,
    refreshing,
    usageRefreshInFlight,
    initialUsageRefreshPending,
    usageRefreshError,
    refreshingTokenUsage,
    addDialogOpen,
    importingAccounts,
    reauthorizeAccount,
    oauthWaitingForCallback,
    exportingAccounts,
    authBusy,
    apiProxyStatus,
    apiProxyKeys,
    apiProxyKeyLogs,
    apiProxyKeysLoading,
    apiProxyUsageStats,
    apiProxyUsageRange,
    apiProxyUsageMetric,
    apiProxyUsageLoading,
    apiProxyUsageClearing,
    apiProxyUsageExporting,
    costAnalyticsLoading,
    costAnalyticsExporting,
    costAnalyticsProgress,
    cloudflaredStatus,
    remoteProxyStatuses,
    remoteProxyLogs,
    remoteDeployProgress,
    startingApiProxy,
    stoppingApiProxy,
    refreshingApiProxyKey,
    bindingCodexProxy,
    restoringCodexProxy,
    savingApiProxyKey,
    refreshingRemoteProxyId,
    deployingRemoteProxyId,
    startingRemoteProxyId,
    stoppingRemoteProxyId,
    readingRemoteLogsId,
    installingDependencyName,
    installingDependencyTargetId,
    installingCloudflared,
    startingCloudflared,
    stoppingCloudflared,
    switchingId,
    warmingAccountId,
    resettingAccountId,
    renamingAccountId,
    pendingDeleteId: deleteCandidate?.id ?? null,
    deleteCandidate,
    deletingAccountId,
    checkingUpdate,
    installingUpdate,
    updateProgress,
    pendingUpdate,
    updateDialogOpen,
    skipPendingUpdateVersion,
    notice,
    openExternalUrl,
    settings,
    settingsLoaded,
    savingSettings,
    detectingAccountId,
    detectAccountModel,
    installedEditorApps,
    hasOpencodeDesktopApp,
    apiProxySupportedModels,
    loadApiProxyKeys,
    loadApiProxyKeyLogs,
    refreshUsage,
    refreshTokenUsage,
    loadCostAnalytics,
    refreshCostAnalytics,
    exportCostAnalytics,
    onDeleteCodexSession,
    checkForAppUpdate,
    installPendingUpdate,
    openDebugUpdateDialog,
    openManualDownloadPage,
    closeUpdateDialog,
    updateSettings,
    onOpenAddDialog,
    onReauthorizeAccount,
    onPrepareOauthLogin,
    onOpenOauthAuthorizationPage,
    onCloseAddDialog,
    onCancelOauthLogin,
    onCompleteOauthCallbackLogin,
    onImportCurrentAuth,
    onCreateApiAccount,
    onTestApiAccountConnection,
    onImportAuthFiles,
    onExportAccounts,
    loadApiProxyStatus,
    onSelectApiProxyUsageRange,
    onSelectApiProxyUsageMetric,
    onExportApiProxyUsage,
    onClearApiProxyUsageStats,
    onStartApiProxy,
    onStopApiProxy,
    onRefreshApiProxyKey,
    onBindCodexToApiProxy,
    onRestoreCodexProxyBinding,
    onCreateApiProxyKey,
    onUpdateApiProxyKey,
    onDeleteApiProxyKey,
    onRegenerateApiProxyKey,
    onRefreshRemoteProxyStatus,
    onDeployRemoteProxy,
    onStartRemoteProxy,
    onStopRemoteProxy,
    onReadRemoteProxyLogs,
    onPickLocalIdentityFile,
    loadCloudflaredStatus,
    onInstallCloudflared,
    onStartCloudflared,
    onStopCloudflared,
    onRenameAccountLabel,
    onToggleAccountApiProxy,
    onDelete,
    onWarmupAccount,
    onUseResetCredit,
    onCancelDelete,
    onConfirmDelete,
    onSwitch,
    onSmartSwitch,
    onUpdateRemoteServers,
    smartSwitching: authBusy,
  };
}
