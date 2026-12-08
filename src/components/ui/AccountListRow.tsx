import type { ReactNode } from "react";
export function AccountListRow({ children, current, selected = false, status, onInspect, className = "" }: { children: ReactNode; current: boolean; selected?: boolean; status: string; onInspect?: () => void; className?: string }) {
  return <article className={`accountRow uiAccountRow status-${status}${current ? " isCurrent" : ""}${selected ? " isSelected" : ""}${className ? ` ${className}` : ""}`} aria-current={current ? "true" : undefined} onClick={onInspect}>{children}</article>;
}
