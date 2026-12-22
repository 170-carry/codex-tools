import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Switch } from "../ui/Switch";
import { useI18n } from "../../i18n/I18nProvider";

export function FastModeSetting({ disabled }: { disabled: boolean }) {
  const { copy } = useI18n();
  const text = copy.settings.fastMode;
  const [enabled, setEnabled] = useState<boolean | null>();
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    if (saving) return;
    let active = true;
    const refresh = async () => {
      try {
        const value = await invoke<boolean | null>("codex_fast_mode");
        if (active) setEnabled(value);
      } catch (cause) {
        if (active) setError(String(cause));
      }
    };
    void refresh();
    window.addEventListener("focus", refresh);
    return () => {
      active = false;
      window.removeEventListener("focus", refresh);
    };
  }, [saving]);

  const toggle = async (next: boolean) => {
    setSaving(true);
    setError("");
    try {
      setEnabled(await invoke<boolean | null>("codex_fast_mode", { enabled: next }));
    } catch (cause) {
      setError(String(cause));
    } finally {
      setSaving(false);
    }
  };

  return (
    <article className="proxyDetailCard">
      <div className="proxyModelCardHeader">
        <span className="proxyLabel">{text.label}</span>
        <Switch checked={enabled === true} onChange={toggle} label={text.label}
          disabled={disabled || enabled == null || saving} />
      </div>
      <p>{enabled === null ? text.unbound : text.description}</p>
      {error && <p className="isError" role="alert">{error}</p>}
    </article>
  );
}
