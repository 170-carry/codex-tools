import { useState } from "react";
import { useI18n } from "../../i18n/I18nProvider";
import type { AccountSummary } from "../../types/app";
import { getUiCopy } from "../accounts/accountCopy";
import { WarmupModelField } from "../WarmupModelField";
import { UtilityDialog } from "./UtilityDialog";
import { PageFrame } from "../ui/PageFrame";
import type { CodexController } from "../../types/workspace";
import type { AccountsGridProps } from "../accounts/types";
import { ClassicAccountsGrid } from "../classic/ClassicAccountsGrid";
import { ClassicMetaStrip } from "../classic/ClassicMetaStrip";
import { ClassicAccountActions } from "../classic/ClassicAccountActions";
import { moveAccountGroup } from "../../utils/accountDisplayOrder";

export function AccountsView({
  c,
}: {
  c: CodexController;
}) {
  const { copy, locale } = useI18n();
  const [warmup, setWarmup] = useState<{ account: AccountSummary; model: string } | null>(null);

  async function confirmWarmup() {
    if (!warmup) return;
    if (warmup.model !== c.settings.accountWarmupModel) {
      try {
        await c.updateSettings(
          { accountWarmupModel: warmup.model },
          { silent: true, throwOnError: true },
        );
      } catch {
        // updateSettings reports the error. Never send with the previous model.
        return;
      }
    }
    setWarmup(null);
    await c.onWarmupAccount(warmup.account);
  }

  const actions: AccountsGridProps = {
    accountOrder: c.settings.accountOrder,
    orderingAccounts: c.savingSettings,
    onMoveAccount: (account, direction) => void c.updateSettings({
      accountOrder: moveAccountGroup(c.accounts, c.settings.accountOrder, account.accountKey, direction),
    }),
    onSmartSwitch: () => void c.onSmartSwitch(),
    smartSwitching: c.smartSwitching,
    accounts: c.accounts,
    loading: c.loading,
    usageRefreshing: c.usageRefreshInFlight,
    showInitialUsageRefresh: c.initialUsageRefreshPending,
    usageRefreshError: c.usageRefreshError,
    exportingAccounts: c.exportingAccounts,
    authBusy: c.authBusy,
    switchingId: c.switchingId,
    warmingAccountId: c.warmingAccountId,
    resettingAccountId: c.resettingAccountId,
    onUseResetCredit: c.onUseResetCredit,
    renamingAccountId: c.renamingAccountId,
    pendingDeleteId: c.pendingDeleteId,
    onExportAll: () => void c.onExportAccounts(),
    onExport: (account) => void c.onExportAccounts(account),
    onReauthorize: (account) => void c.onReauthorizeAccount(account),
    onEditApiAccount: c.apiAccountEditor.open,
    onWarmup: (account) => setWarmup({ account, model: c.settings.accountWarmupModel }),
    onRename: c.onRenameAccountLabel,
    onToggleApiProxy: c.onToggleAccountApiProxy,
    onSwitch: c.onSwitch,
    onDelete: (account) => void c.onDelete(account),
  };
  return (
    <PageFrame kind="list" className="accountsPage">
      <ClassicAccountsGrid
        {...actions}
        detection={c.settings.modelDetection}
        detectionResults={c.settings.modelDetectionResults}
        tokenUsage={c.tokenUsage}
        tokenUsageError={c.tokenUsageError}
        leadingContent={
          <ClassicMetaStrip
            accounts={c.accounts}
            exportingAccounts={c.exportingAccounts}
            onExportAccounts={actions.onExportAll}
          />
        }
        toolbarActions={
          <ClassicAccountActions
            onOpenAddDialog={c.onOpenAddDialog}
            onSmartSwitch={actions.onSmartSwitch}
            smartSwitching={c.smartSwitching || c.authBusy}
          />
        }
      />
      {warmup && (
        <UtilityDialog
          title={getUiCopy(locale).warmup}
          description={warmup.account.label}
          closeLabel={copy.common.close}
          onClose={() => setWarmup(null)}
          dismissible={!c.savingSettings}
          actions={
            <>
              <button type="button" className="ghost" disabled={c.savingSettings} onClick={() => setWarmup(null)}>
                {copy.accountDeleteDialog.cancel}
              </button>
              <button type="button" className="primary" disabled={c.savingSettings || c.authBusy} onClick={confirmWarmup}>
                {getUiCopy(locale).warmup}
              </button>
            </>
          }
        >
          <WarmupModelField
            value={warmup.model}
            disabled={c.savingSettings}
            onChange={(model) => setWarmup({ ...warmup, model })}
          />
        </UtilityDialog>
      )}
    </PageFrame>
  );
}
