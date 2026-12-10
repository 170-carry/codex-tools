import { useLayoutEffect, useRef } from "react";

const selectedButton = '[aria-current="page"], [aria-pressed="true"], [aria-selected="true"]';

export function SlidingSelection({ value }: { value: string }) {
  const indicator = useRef<HTMLDivElement>(null);

  useLayoutEffect(() => {
    const marker = indicator.current!;
    const group = marker.parentElement!;
    const target = group.querySelector<HTMLButtonElement>(selectedButton);
    if (!target) {
      marker.hidden = true;
      return;
    }

    const align = () => {
      const { offsetLeft, offsetTop, offsetWidth, offsetHeight } = target;
      marker.style.setProperty("--selection-x", `${offsetLeft}px`);
      marker.style.setProperty("--selection-y", `${offsetTop}px`);
      marker.style.setProperty("--selection-width", `${offsetWidth}`);
      marker.style.setProperty("--selection-height", `${offsetHeight}px`);
      marker.hidden = false;
    };

    align();
    const sizes = new ResizeObserver(align);
    sizes.observe(group);
    for (const button of group.querySelectorAll("button")) sizes.observe(button);
    return () => sizes.disconnect();
  }, [value]);

  return <div ref={indicator} className="slidingSelection" aria-hidden="true" />;
}
