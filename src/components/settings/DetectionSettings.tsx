import { useState } from "react";
import { detectionCopy } from "../../i18n/detectionCopy";
import type { DetectionMode, ModelDetectionSettings } from "../../types/app";
import { EditorMultiSelect } from "../EditorMultiSelect";
import { SwitchField } from "../SwitchField";
import { PelicanViewer } from "./PelicanViewer";
import type { SettingsWorkspace } from "./useSettingsWorkspace";

// Models shared by Codex Tools and the bundled Dubias reference bank.
const models = [
  "gpt-6.3-astra", "gpt-6.2-sol", "gpt-6.2-astra", "gpt-6.1-sol", "gpt-6.1-terra",
  "gpt-6-astra", "gpt-6-sol", "gpt-6-luna", "gpt-5.6-sol", "gpt-5.6-terra",
  "gpt-5.6-luna", "gpt-5.5", "gpt-5.4",
];

export function DetectionSettings({ workspace }: { workspace: SettingsWorkspace }) {
  const {
    locale, copy, settings, savingSettings, onUpdateSettings, warmupAccounts,
    detectionProgress, detectAccountModel,
  } = workspace;
  const t = detectionCopy[locale];
  const config = settings.modelDetection;
  const [mode, setMode] = useState<DetectionMode>(detectionProgress?.mode ?? "fingerprint");
  const [drawingModel, setDrawingModel] = useState(config.model);
  const [drawingIds, setDrawingIds] = useState<string[]>([]);
  const [previewId, setPreviewId] = useState<string | null>(null);
  const pelican = mode === "pelican";
  const model = pelican ? drawingModel : config.model;
  const busy = savingSettings || Boolean(detectionProgress);
  const runningIds = new Set(detectionProgress?.runningIds);
  const selected = new Set(pelican ? drawingIds : config.accountIds);
  const accountIds = warmupAccounts.map(({ id }) => id);
  const batch = accountIds.filter((id) => selected.has(id));
  const allSelected = batch.length === accountIds.length;
  const update = (patch: Partial<ModelDetectionSettings>) =>
    onUpdateSettings({ modelDetection: { ...config, ...patch } });
  const select = (ids: string[]) => pelican ? setDrawingIds(ids) : update({ accountIds: ids });
  const run = (ids: string[]) => void detectAccountModel({ ids, mode, model });
  const fingerprintFields = [
    { label: t.interval, value: String(config.intervalHours),
      options: [1, 3, 6, 12, 24, 48, 72, 168].map((n) => ({ id: String(n), label: `${n} ${t.hours}` })),
      change: (hours: string) => update({ intervalHours: Number(hours) }) },
    { label: t.threshold, value: String(config.minConfidence),
      options: [70, 80, 85, 90, 95, 99].map((n) => ({ id: String(n), label: `${n}%` })),
      change: (value: string) => update({ minConfidence: Number(value) }) },
  ];
  const formatDate = (time: number) => new Date(time * 1000).toLocaleString(locale, {
    month: "short", day: "numeric", hour: "2-digit", minute: "2-digit",
  });

  return (
    <div className="settingsGroup">
      <div className="detectionToolbar">
        <div className="modeGroup detectionModes" role="group" aria-label={t.title}>
          {(["fingerprint", "pelican"] as const).map((key) => (
            <button key={key} type="button" aria-pressed={mode === key}
              className={mode === key ? "primary" : "ghost"}
              onClick={() => setMode(key)}>{t[key]}</button>
          ))}
        </div>
        {pelican && <button type="button" className="ghost" onClick={() => setPreviewId("")}>{t.example}</button>}
      </div>
      {!pelican && <SwitchField
        checked={config.enabled}
        onChange={(enabled) => update({ enabled })}
        label={t.auto}
        checkedText={copy.settings.accountWarmup.checkedText}
        uncheckedText={copy.settings.accountWarmup.uncheckedText}
        disabled={savingSettings}
      />}
      <div className="detectionFields">
        <label>
          <span>{pelican ? t.drawModel : t.model}</span>
          <EditorMultiSelect options={models.map((id) => ({ id, label: id }))} value={model}
            ariaLabel={pelican ? t.drawModel : t.model} disabled={busy}
            onChange={(value) => pelican ? setDrawingModel(value) : update({ model: value })} />
        </label>
        {!pelican && fingerprintFields.map(({ label, value, options, change }) => (
          <label key={label}>
            <span>{label}</span>
            <EditorMultiSelect options={options} value={value} ariaLabel={label}
              onChange={change} disabled={busy} />
          </label>
        ))}
      </div>
      <div className="detectionHint">
        <span>{pelican ? t.pelicanHint : t.hint}</span>
        {!pelican && <span>{t.rule}</span>}
      </div>
      {accountIds.length > 0 && (
        <div className="detectionToolbar detectionBatch">
          <button type="button" className="ghost" disabled={busy}
            onClick={() => select(allSelected ? [] : accountIds)}>{allSelected ? t.clear : t.all}</button>
          {detectionProgress && (
            <span className="detectionOutcome" role="status">
              {detectionProgress.mode === "pelican"
                ? `${t.pelican} · ${t.finished} ${detectionProgress.completed}`
                : `${t.running} ${detectionProgress.completed + 1}`} / {detectionProgress.total}
            </span>
          )}
          <button type="button" className="primary" disabled={busy || !batch.length}
            onClick={() => run(batch)}>{t.batch} ({batch.length})</button>
        </div>
      )}
      <div className="detectionAccounts">
        {!warmupAccounts.length && <span className="settingValueMuted">{t.empty}</span>}
        {warmupAccounts.map((account) => {
          const { id, label } = account;
          const checked = selected.has(id);
          const running = detectionProgress?.mode === mode && runningIds.has(id);
          const drawing = pelican ? settings.pelicanResults[id] : null;
          const last = settings.modelDetectionResults[id];
          const result = last?.model === config.model ? last : null;
          const warning = result?.warning;
          const previous = warning && result.checkedAt !== warning.checkedAt;
          return (
            <div key={id} className="detectionAccount">
              <label>
                <input type="checkbox" checked={checked} disabled={busy}
                  onChange={() => select(checked ? batch.filter((key) => key !== id) : [...batch, id])} />
                <span>{label}</span>
              </label>
              <div className="detectionOutcome" aria-live="polite">
                {running ? (pelican ? t.drawing : t.running) : pelican ? (
                  drawing ? <>
                    <span>{t[drawing.status]}</span>
                    <span>{drawing.model}</span>
                    <time>{formatDate(drawing.checkedAt)}</time>
                  </> : t.never
                ) : result ? (
                  <>
                    <span className={result.status === "suspected" ? "modelWarningBadge" : ""}>{t[result.status]}</span>
                    {result.candidate && result.probability !== null &&
                      <span>{result.candidate} · {(result.probability * 100).toFixed(1)}%</span>}
                    <time>{formatDate(result.checkedAt)}</time>
                    {previous && <span className="modelWarningBadge">{t.prior} · {formatDate(warning.checkedAt)}</span>}
                  </>
                ) : t.never}
              </div>
              <div className="detectionActions">
                {pelican && drawing?.preview && (
                  <button type="button" className="ghost" onClick={() => setPreviewId(id)}>
                    {drawing.status === "drawn" && !running ? t.preview : t.previousPreview}
                  </button>
                )}
                <button type="button" className="rowSwitchButton" disabled={busy}
                  onClick={() => run([id])}>{pelican ? t.draw : t.now}</button>
              </div>
            </div>
          );
        })}
      </div>
      {previewId !== null && (
        <PelicanViewer workspace={workspace} id={previewId} onSelect={setPreviewId}
          onClose={() => setPreviewId(null)} />
      )}
    </div>
  );
}
