import { Presence } from "./ui/Presence";
import { SearchField } from "./ui/SearchField";
import { UtilityDialog } from "./workspace/UtilityDialog";
import { uiCopy } from "../i18n/uiCopy";
import { PageFrame } from "./ui/PageFrame";
import { ClassicAnalyticsHeader } from "./classic/ClassicAnalyticsHeader";
import { ClassicProjectRows } from "./classic/ClassicProjectRows";
import { useMemo, useState } from "react";
import { useI18n } from "../i18n/I18nProvider";
import { getPageLayoutCopy } from "../i18n/pageLayoutCopy";
import { KeyQuotaTable } from "./analytics/KeyQuotaTable";
import { AnalyticsOverview } from "./analytics/AnalyticsOverview";
import { SectionTabs } from "./ui/SectionTabs";
import { AnalyticsBudget } from "./analytics/AnalyticsBudget";
import { UsageHeatmap } from "./analytics/UsageHeatmap";
import { SessionTable } from "./analytics/SessionTable";
import { TopPrompts } from "./analytics/TopPrompts";
import { useSessionActions } from "./analytics/useSessionActions";
import {
  formatDateTime,
  formatNumber,
  progressStageLabel,
} from "./analytics/formatting";
import type { AnalyticsPanelProps } from "./analytics/types";

export function AnalyticsPanel({
  apiProxyKeys,
  apiProxyKeyQuota,
  analytics,
  error,
  loading,
  exporting,
  progress,
  weeklyBudgetUsd,
  savingSettings,
  onExport,
  onRefresh,
  onDeleteSession,
  onUpdateWeeklyBudget,
}: AnalyticsPanelProps) {
  const { copy, locale } = useI18n();
  const text = copy.analytics;
  const layout = getPageLayoutCopy(locale);
  const [sessionQuery, setSessionQuery] = useState("");
  const sessionActions = useSessionActions(onDeleteSession);
  const sessions = useMemo(() => {
    const search = sessionQuery.trim().toLocaleLowerCase();
    return (analytics?.sessions ?? []).filter(
      (session) =>
        !search ||
        [
          session.sessionId,
          session.parentSessionId,
          session.projectName,
          session.projectPath,
          session.model,
        ]
          .filter(Boolean)
          .join(" ")
          .toLocaleLowerCase()
          .includes(search),
    );
  }, [analytics?.sessions, sessionQuery]);
  const percent = Math.max(
    0,
    Math.min(100, Math.round(progress?.percent ?? (loading ? 6 : 0))),
  );
  const sections = [
    {
      id: "projects",
      count: analytics?.projects.length ?? 0,
      label: layout.projects,
      content: (
        <section className="analyticsBlock analyticsBlockProjects">
          <h3>{text.projectsTitle}</h3>
          <ClassicProjectRows
            projects={analytics?.projects ?? []}
            locale={locale}
          />
        </section>
      ),
    },
    {
      id: "sessions",
      count: analytics?.sessions.length ?? 0,
      label: layout.sessions,
      content: (
        <section className="analyticsBlock analyticsBlockSessions">
          <h3>{text.sessionsTitle}</h3>
          <div className="analyticsSessionTools">
            <SearchField
              className="analyticsSearch"
              aria-label={layout.searchSessions}
              placeholder={layout.searchSessions}
              value={sessionQuery}
              onValueChange={setSessionQuery}
            />
            <span>
              {sessions.length} {layout.sessions}
            </span>
          </div>
          <SessionTable
            sessions={sessions}
            locale={locale}
            text={text}
            pendingDeleteSessionId={sessionActions.pendingDeleteSessionId}
            deletingSessionId={sessionActions.deletingSessionId}
            onDeleteSession={sessionActions.handleDeleteSession}
          />
          {sessions.length === 0 ? (
            <p className="analyticsNoResults">{layout.noResults}</p>
          ) : null}
        </section>
      ),
    },
    {
      id: "activity",
      label: layout.activity,
      content: (
        <section className="analyticsBlock analyticsBlockHeatmap">
          <h3>{uiCopy(locale).history}</h3>
          <UsageHeatmap
            buckets={analytics?.heatmap ?? []}
            locale={locale}
            copy={text}
          />
        </section>
      ),
    },
    {
      id: "prompts",
      label: layout.prompts,
      content: (
        <section className="analyticsBlock analyticsBlockPrompts">
          <h3>{text.topPromptsTitle}</h3>
          <TopPrompts prompts={analytics?.topPrompts ?? []} locale={locale} />
          {!analytics?.topPrompts.length ? (
            <p className="analyticsNoResults">{layout.noResults}</p>
          ) : null}
        </section>
      ),
    },
  ];
  return (
    <PageFrame kind="analysis" className="analyticsPage classicAnalyticsPage">
      <div className="analyticsShell">
        <ClassicAnalyticsHeader
          text={text}
          loading={loading}
          exporting={exporting}
          onRefresh={onRefresh}
          onExport={onExport}
        />
        {error ? (
          <div className="analyticsNotice tone-danger" role="alert">
            <strong>{text.errorTitle}</strong>
            <span>{error}</span>
          </div>
        ) : null}
        {loading || progress ? (
          <div className="analyticsProgress" aria-live="polite">
            <div>
              <strong>{progressStageLabel(progress, text)}</strong>
              <span>
                {progress && progress.totalFiles > 0
                  ? `${formatNumber(progress.processedFiles, locale)} / ${formatNumber(progress.totalFiles, locale)} ${text.sourceFiles}`
                  : text.loadingDescription}
              </span>
            </div>
            <div className="analyticsProgressMeter" aria-label={`${percent}%`}>
              <i style={{ width: `${percent}%` }} />
            </div>
            <b>{percent}%</b>
            {progress?.currentPath ? (
              <code title={progress.currentPath}>{progress.currentPath}</code>
            ) : null}
          </div>
        ) : null}
        <AnalyticsOverview analytics={analytics} text={text} locale={locale} />
        <SectionTabs
          label={text.title}
          initial="sessions"
          sections={[
            sections[1],
            {
              id: "keyQuota",
              label: copy.apiProxy.keyQuotaTab,
              content: <KeyQuotaTable keys={apiProxyKeys} rows={apiProxyKeyQuota} />,
            },
            sections[0],
            sections[2],
            sections[3],
            {
              id: "budget",
              label: text.budgetTitle,
              content: (
                <AnalyticsBudget
                  analytics={analytics}
                  weeklyBudgetUsd={weeklyBudgetUsd}
                  saving={savingSettings}
                  onUpdate={onUpdateWeeklyBudget}
                  text={text}
                />
              ),
            },
          ]}
        />

        <Presence present={!!sessionActions.pendingSession}>{sessionActions.pendingSession && (
          <UtilityDialog
            role="alertdialog"
            title={text.sessionDeleteConfirm}
            description={sessionActions.pendingSession.projectName + " · " + sessionActions.pendingSession.sessionId}
            closeLabel={uiCopy(locale).close}
            onClose={sessionActions.cancelDelete}
            dismissible={!sessionActions.deletingSessionId}
            showClose={false}
            actions={<><button type="button" disabled={!!sessionActions.deletingSessionId} onClick={sessionActions.cancelDelete}>{uiCopy(locale).close}</button><button type="button" className="danger" disabled={!!sessionActions.deletingSessionId} onClick={() => void sessionActions.confirmDelete()}>{sessionActions.deletingSessionId ? text.sessionDeleting : text.sessionDeleteConfirm}</button></>}
          />
        )}
        </Presence>
        {!loading && (!analytics || analytics.eventCount === 0) ? (
          <p className="analyticsNoResults">{text.emptyDescription}</p>
        ) : null}
        {analytics ? (
          <footer className="analyticsFoot">
            <span>
              {text.updated}: {formatDateTime(analytics.updatedAt, locale)}
            </span>
            <span>
              {text.sourceFiles}: {analytics.sourcePathCount}
            </span>
            {analytics.failedPathCount > 0 ? (
              <span>
                {text.failedSources}: {analytics.failedPathCount}
              </span>
            ) : null}
            {analytics.unresolvedForkCount > 0 ? (
              <span>
                {text.unresolvedForks}: {analytics.unresolvedForkCount}
              </span>
            ) : null}
            {analytics.unresolvedUsageEventCount > 0 ? (
              <span>
                {text.usageAnomalies}: {analytics.unresolvedUsageEventCount}
              </span>
            ) : null}
            <span title={analytics.pricingSource}>{text.pricingEstimate}</span>
          </footer>
        ) : null}
      </div>
    </PageFrame>
  );
}
