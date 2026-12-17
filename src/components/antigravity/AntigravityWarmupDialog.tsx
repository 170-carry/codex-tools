import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n/I18nProvider";
import { antigravityText } from "../../i18n/antigravityCopy";
import { claudeText } from "../../i18n/claudeCopy";
import { SettingsRow } from "../ui/SettingsRow";
import { Switch } from "../ui/Switch";
import { UtilityDialog } from "../workspace/UtilityDialog";

type Schedule = {
  minute: number | null;
  lastAttempt: string | null;
  completed: boolean | null;
};

export function AntigravityWarmupDialog({ onClose }: { onClose: () => void }) {
  const { locale } = useI18n();
  const at = antigravityText(locale);
  const ct = claudeText(locale);
  const [schedule, setSchedule] = useState<Schedule | null>(null);
  const [enabled, setEnabled] = useState(false);
  const [time, setTime] = useState("09:00");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    void invoke<Schedule>("antigravity_get_warmup").then(next => {
      setSchedule(next);
      if (next.minute !== null) {
        setEnabled(true);
        setTime([Math.floor(next.minute / 60), next.minute % 60].map(n => String(n).padStart(2, "0")).join(":"));
      }
    }).catch(e => setError(String(e)));
  }, []);

  const save = async () => {
    setSaving(true);
    const [hour, minute] = time.split(":").map(Number);
    try {
      await invoke("antigravity_set_warmup", { minute: enabled ? hour * 60 + minute : null });
      onClose();
    } catch (e) {
      setError(String(e));
      setSaving(false);
    }
  };

  return <UtilityDialog title={at("Scheduled warm-up")} closeLabel={ct("Close")} onClose={onClose} dismissible={!saving}
    description={at("While Codex Tools is running, send one short request each day using the current agy CLI login and default model. This uses quota.")}
    actions={<>
      <button type="button" className="ghost" disabled={saving} onClick={onClose}>{ct("Cancel")}</button>
      <button type="button" className="primary" disabled={saving || !schedule || (enabled && !time)}
        onClick={() => void save()}>{saving ? ct("Saving…") : at("Save")}</button>
    </>}>
    <SettingsRow label={at("Daily warm-up")}>
      <Switch label={at("Daily warm-up")} checked={enabled} disabled={!schedule || saving} onChange={setEnabled} />
    </SettingsRow>
    <SettingsRow label={at("Local time")}>
      <input type="time" aria-label={at("Local time")} disabled={!enabled || saving}
        value={time} onChange={event => setTime(event.currentTarget.value)} />
    </SettingsRow>
    {schedule?.lastAttempt && <p role="status">{schedule.lastAttempt} · {at(
      schedule.completed === null ? "Request started" : schedule.completed ? "Request completed" : "Request failed. Check agy login."
    )}</p>}
    {error && <p role="alert" className="uiFormMessage isError">{error}</p>}
  </UtilityDialog>;
}
