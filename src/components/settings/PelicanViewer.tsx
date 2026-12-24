import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { detectionCopy } from "../../i18n/detectionCopy";
import { EditorMultiSelect } from "../EditorMultiSelect";
import { UtilityDialog } from "../workspace/UtilityDialog";
import type { SettingsWorkspace } from "./useSettingsWorkspace";

// Parse in an inert template. SVG image mode supports SMIL and CSS without running
// model-generated scripts, navigating the webview, or loading external resources.
function svgImage(html: string) {
  const template = document.createElement("template");
  template.innerHTML = html;
  const svg = template.content.querySelector("svg");
  if (!svg) throw new Error("Missing SVG");
  const styles = document.createElementNS(svg.namespaceURI, "style");
  for (const style of template.content.querySelectorAll("style")) {
    if (!svg.contains(style)) styles.append(style.textContent ?? "");
  }
  if (styles.hasChildNodes()) svg.prepend(styles);
  const source = new XMLSerializer().serializeToString(svg);
  return URL.createObjectURL(new Blob([source], { type: "image/svg+xml" }));
}

function PelicanImage({ id, label, error }: { id: string; label: string; error: string }) {
  const [src, setSrc] = useState<string | null>(null);
  useEffect(() => {
    let active = true;
    let url: string | undefined;
    void invoke<string>("get_pelican_html", { id }).then((html) => {
      if (!active) return;
      url = svgImage(html);
      setSrc(url);
    }).catch(() => { if (active) setSrc(""); });
    return () => {
      active = false;
      if (url) URL.revokeObjectURL(url);
    };
  }, [id]);
  if (src === null) return <span role="status">…</span>;
  if (!src) return <span role="alert">{error}</span>;
  return <img alt={label} src={src} onError={() => setSrc("")} />;
}

type PelicanViewerProps = {
  workspace: SettingsWorkspace;
  id: string;
  onSelect: (id: string) => void;
  onClose: () => void;
};

export function PelicanViewer({ workspace, id, onSelect, onClose }: PelicanViewerProps) {
  const { locale, copy, warmupAccounts, settings } = workspace;
  const t = detectionCopy[locale];
  const items = warmupAccounts.filter((account) => settings.pelicanResults[account.id]?.preview);
  const index = items.findIndex((item) => item.id === id);
  const preview = settings.pelicanResults[id]?.preview;
  const title = id ? items[index]?.label ?? t.pelican : t.example;
  const description = preview
    ? `${preview.model} · ${new Date(preview.checkedAt * 1000).toLocaleString(locale)}`
    : t.pelican;
  return (
    <UtilityDialog className="pelicanDialog" title={title} description={description}
      closeLabel={copy.common.close} onClose={onClose}
      actions={index >= 0 && items.length > 1 && (
        <>
          <span>{index + 1} / {items.length}</span>
          <EditorMultiSelect options={items} value={id} onChange={onSelect} ariaLabel={t.preview} />
          <button type="button" disabled={!index} onClick={() => onSelect(items[index - 1].id)}>←</button>
          <button type="button" disabled={index === items.length - 1}
            onClick={() => onSelect(items[index + 1].id)}>→</button>
        </>
      )}>
      <div className="pelicanStage">
        {id ? <PelicanImage key={id + preview?.checkedAt} id={id} label={title} error={t.previewError} />
          : <iframe sandbox="" src="/pelican.html" title={t.example} />}
      </div>
    </UtilityDialog>
  );
}
