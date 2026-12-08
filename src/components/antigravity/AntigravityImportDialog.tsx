import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n/I18nProvider";
import { antigravityText } from "../../i18n/antigravityCopy";
import { claudeText } from "../../i18n/claudeCopy";
import { savedAuthorizationApp } from "../../utils/authorizationApp";
import { AuthorizationAppPicker } from "../accounts/import/AuthorizationAppPicker";
import { ImportMethods } from "../ui/ImportMethods";
import { UtilityDialog } from "../workspace/UtilityDialog";
import type { AntigravityAccounts, AntigravityLogin } from "./types";

export function AntigravityImportDialog({ onSaved, onClose }: {
  onSaved: (data: AntigravityAccounts) => void;
  onClose: () => void;
}) {
  const { locale } = useI18n();
  const at = antigravityText(locale);
  const ct = claudeText(locale);
  const [route, setRoute] = useState<"oauth" | "current">("oauth");
  const [label, setLabel] = useState("");
  const [login, setLogin] = useState<AntigravityLogin | null>(null);
  const session = useRef<string | null>(null);
  const mounted = useRef(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      if (session.current) void invoke("antigravity_cancel_oauth", { sessionId: session.current });
      session.current = null;
    };
  }, []);

  const start = async () => {
    setBusy(true);
    setError("");
    try {
      const next = await invoke<AntigravityLogin>("antigravity_prepare_oauth");
      if (!mounted.current) {
        await invoke("antigravity_cancel_oauth", { sessionId: next.sessionId });
        return;
      }
      session.current = next.sessionId;
      setLogin(next);
      const completion = invoke<AntigravityAccounts>("antigravity_complete_oauth", { sessionId: next.sessionId, label: label || null });
      // Start waiting before opening the browser so an immediate callback is retained.
      const open = invoke("open_authorization_url", { url: next.url, application: savedAuthorizationApp()?.path ?? null });
      void open.catch(e => { if (session.current === next.sessionId) setError(String(e)); });
      const data = await completion;
      if (session.current === next.sessionId) onSaved(data);
    } catch (e) {
      if (mounted.current) setError(String(e));
    } finally {
      if (mounted.current) {
        setBusy(false);
        setLogin(null);
      }
    }
  };
  const importCurrent = async () => {
    setBusy(true);
    setError("");
    try {
      onSaved(await invoke<AntigravityAccounts>("antigravity_import_current", { label: label || null }));
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };

  return <UtilityDialog className="antigravityImportDialog" title={at("Add Antigravity account")} closeLabel={ct("Close")} onClose={onClose} dismissible={route === "oauth" || !busy}
    actions={<><button className="ghost" type="button" disabled={route === "current" && busy} onClick={onClose}>{ct("Cancel")}</button>
      <button className="primary" type="button" disabled={busy} onClick={() => void (route === "oauth" ? start() : importCurrent())}>
        {busy ? route === "oauth" ? at("Waiting for Google authorization…") : ct("Saving…") : route === "oauth" ? at("Authorize with Google") : ct("Import desktop login")}
      </button></>}>
    <div className="uiImportLayout"><ImportMethods value={route} disabled={busy} onChange={setRoute} methods={[
      { id: "oauth", label: at("Authorize with Google") }, { id: "current", label: ct("Import desktop login") },
    ]} /><div className="uiImportMain">
      <label>{at("Label (optional)")}<input value={label} disabled={busy} onChange={e => setLabel(e.target.value)} /></label>
      {route === "oauth" && <AuthorizationAppPicker disabled={busy} />}
      {login && <div className="antigravityAuthorizationActions">
        <button type="button" className="ghost" onClick={() => void invoke("open_authorization_url", { url: login.url, application: savedAuthorizationApp()?.path ?? null }).catch(e => setError(String(e)))}>{at("Open authorization")}</button>
        <button type="button" className="ghost" onClick={() => void navigator.clipboard.writeText(login.url).then(() => setCopied(true)).catch(e => setError(String(e)))}>{at(copied ? "Copied" : "Copy authorization link")}</button>
      </div>}
      {error && <p role="alert" className="uiFormMessage isError">{error}</p>}
    </div></div>
  </UtilityDialog>;
}
