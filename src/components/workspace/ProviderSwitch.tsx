import { providerNames, type AccountProvider } from "./accountProviders";
import { SlidingSelection } from "../ui/SlidingSelection";
export type { AccountProvider } from "./accountProviders";
export function ProviderSwitch({
  provider,
  onChange,
}: {
  provider: AccountProvider;
  onChange: (provider: AccountProvider) => void;
}) {
  return (
    <div className="providerSwitch" role="group" aria-label="Codex / Claude / Antigravity">
      {(["codex", "claude", "antigravity"] as const).map((value) => (
        <button
          type="button"
          key={value}
          aria-pressed={provider === value}
          title={providerNames[value]}
          aria-label={providerNames[value]}
          className={provider === value ? "isActive" : ""}
          onClick={() => onChange(value)}
        >
          <img src={`/providers/${value}.svg`} alt="" aria-hidden="true" />
          <span>{providerNames[value]}</span>
        </button>
      ))}
      <SlidingSelection value={provider} />
    </div>
  );
}
