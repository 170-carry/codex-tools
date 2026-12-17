import { useEffect, useRef, useState, type ChangeEvent, type DragEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useI18n } from "../../i18n/I18nProvider";
import { antigravityText } from "../../i18n/antigravityCopy";
import { claudeText } from "../../i18n/claudeCopy";
import { savedAuthorizationApp } from "../../utils/authorizationApp";
import { AuthorizationAppPicker } from "../accounts/import/AuthorizationAppPicker";
import { Button } from "../ui/Button";
import { ImportMethods } from "../ui/ImportMethods";
import { UtilityDialog } from "../workspace/UtilityDialog";
import type { AntigravityAccounts, AntigravityLogin } from "./types";

type Route = "oauth" | "current" | "files" | "json";

export function AntigravityImportDialog({ onSaved, onClose }: {
  onSaved: (data: AntigravityAccounts) => void;
  onClose: () => void;
}) {
  const { copy, locale } = useI18n();
  const at = antigravityText(locale);
  const ct = claudeText(locale);
  const [route, setRoute] = useState<Route>("oauth");
  const [label, setLabel] = useState("");
  const [content, setContent] = useState("");
  const [files, setFiles] = useState<File[]>([]);
  const [login, setLogin] = useState<AntigravityLogin | null>(null);
  const session = useRef<string | null>(null);
  const mounted = useRef(false);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [dragging, setDragging] = useState(false);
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

  const mergeFiles = (picked: File[]) => {
    if (picked.length === 0) return;
    setFiles(current => {
      const next = new Map<string, File>();
      for (const file of current) next.set(file.name, file);
      for (const file of picked) next.set(file.name, file);
      return Array.from(next.values());
    });
    setError("");
  };

  const handleFilesPicked = (event: ChangeEvent<HTMLInputElement>) => {
    mergeFiles(Array.from(event.currentTarget.files ?? []));
    event.currentTarget.value = "";
  };

  const handleDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault();
    setDragging(false);
    if (busy) return;
    mergeFiles(Array.from(event.dataTransfer.files ?? []));
  };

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
  const importCredentials = async () => {
    setBusy(true);
    setError("");
    try {
      const contents = route === "files"
        ? await Promise.all(files.map(file => file.text()))
        : [content];
      onSaved(await invoke<AntigravityAccounts>("antigravity_import_accounts", {
        contents,
        label: label || null,
      }));
    } catch (e) { setError(String(e)); }
    finally { setBusy(false); }
  };

  const incomplete =
    route === "files"
      ? files.length === 0
      : route === "json"
        ? !content.trim()
        : false;
  const submit = () => {
    if (route === "oauth") void start();
    else if (route === "current") void importCurrent();
    else void importCredentials();
  };
  const submitLabel = busy
    ? route === "oauth"
      ? at("Waiting for Google authorization…")
      : ct("Saving…")
    : route === "oauth"
      ? at("Authorize with Google")
      : route === "current"
        ? ct("Import desktop login")
        : ct("Save account");

  return <UtilityDialog className="addAuthDialog antigravityImportDialog" title={at("Add Antigravity account")} closeLabel={ct("Close")} onClose={onClose} dismissible={route === "oauth" || !busy}
    actions={<><button className="ghost" type="button" disabled={route !== "oauth" && busy} onClick={onClose}>{ct("Cancel")}</button>
      <Button busy={busy} variant="primary" className="primary" type="button" disabled={busy || incomplete} onClick={submit}>{submitLabel}</Button></>}>
    <div className="uiImportWorkspace">
      <ImportMethods value={route} disabled={busy} onChange={next => { setRoute(next); setError(""); }} methods={[
        { id: "oauth", label: at("Authorize with Google") },
        { id: "current", label: ct("Import desktop login") },
        { id: "files", label: ct("Import files") },
        { id: "json", label: ct("Paste credentials") },
      ]} />
      <div className="uiImportBody addAccountPanel">
        <label className="addOauthField">
          <span className="addOauthFieldLabel">{at("Label (optional)")}</span>
          <input className="addOauthInput" value={label} disabled={busy} onChange={e => setLabel(e.target.value)} />
        </label>
        {route === "oauth" && <AuthorizationAppPicker disabled={busy} />}
        {route === "files" && <div className="antigravityDropSection">
          <div
            className={`antigravityDropzone${dragging ? " isDragging" : ""}`}
            onClick={() => !busy && fileInputRef.current?.click()}
            onDragOver={e => { e.preventDefault(); if (!busy) setDragging(true); }}
            onDragLeave={() => setDragging(false)}
            onDrop={handleDrop}
            role="button"
            tabIndex={busy ? -1 : 0}
            onKeyDown={e => { if ((e.key === "Enter" || e.key === " ") && !busy) { e.preventDefault(); fileInputRef.current?.click(); } }}
          >
            <svg viewBox="0 0 24 24" aria-hidden="true">
              <path d="M12 15V4m0 0-4 4m4-4 4 4M4 16v2a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-2" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
            </svg>
            <span>{copy.addAccount.uploadChooseFiles}</span>
          </div>
          {files.length > 0 && <ul className="antigravitySelectedFiles">
            {files.map(file => (
              <li key={file.name}>
                <span>{file.name}</span>
                <button type="button" className="uiIconButton" disabled={busy} aria-label={ct("Cancel")}
                  onClick={() => setFiles(current => current.filter(item => item.name !== file.name))}>
                  <svg viewBox="0 0 24 24" aria-hidden="true"><path d="m7 7 10 10M7 17 17 7" /></svg>
                </button>
              </li>
            ))}
          </ul>}
          <input ref={fileInputRef} className="visuallyHidden" tabIndex={-1} aria-hidden="true"
            type="file" multiple accept=".json,application/json" onChange={handleFilesPicked} />
        </div>}
        {route === "json" && <label className="addOauthField">
          <span className="addOauthFieldLabel">{at("Antigravity credentials JSON")}</span>
          <textarea className="addOauthTextarea addSessionTextarea" value={content} disabled={busy} onChange={e => setContent(e.target.value)}
            placeholder='{"accounts":[{"label":"…","credentials":{"token":{"access_token":"…","refresh_token":"…","token_type":"Bearer","expiry":"…"},"auth_method":"consumer","id_token_email":"…"}}]}'
            rows={8} spellCheck={false} />
        </label>}
        {login && <div className="antigravityAuthorizationActions">
          <button type="button" className="ghost" onClick={() => void invoke("open_authorization_url", { url: login.url, application: savedAuthorizationApp()?.path ?? null }).catch(e => setError(String(e)))}>{at("Open authorization")}</button>
          <button type="button" className="ghost" onClick={() => void navigator.clipboard.writeText(login.url).then(() => setCopied(true)).catch(e => setError(String(e)))}>{at(copied ? "Copied" : "Copy authorization link")}</button>
        </div>}
        {error && <p role="alert" className="uiFormMessage isError">{error}</p>}
      </div>
    </div>
  </UtilityDialog>;
}
