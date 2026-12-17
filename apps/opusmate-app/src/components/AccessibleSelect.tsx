import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ChevronDown } from "lucide-react";

export interface SelectOption { value: string; label: string; }
export function AccessibleSelect({ value, options, onChange, ariaLabel, className = "", title }: {
  value: string | number; options: SelectOption[]; onChange: (value: string) => void; ariaLabel?: string; className?: string; title?: string;
}) {
  const [open, setOpen] = useState(false);
  const [active, setActive] = useState(0);
  const [query, setQuery] = useState("");
  const root = useRef<HTMLDivElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const normalized = String(value);
  const selected = Math.max(0, options.findIndex((option) => option.value === normalized));
  const listId = useMemo(() => `select-${Math.random().toString(36).slice(2)}`, []);
  useEffect(() => {
    if (!open) return;
    list.current?.focus();
    const dismiss = (event: PointerEvent) => { if (!root.current?.contains(event.target as Node)) setOpen(false); };
    document.addEventListener("pointerdown", dismiss);
    return () => document.removeEventListener("pointerdown", dismiss);
  }, [open]);
  function choose(index: number) { const option = options[index]; if (option) onChange(option.value); setOpen(false); setQuery(""); root.current?.querySelector<HTMLButtonElement>(".select-trigger")?.focus(); }
  function keyDown(event: KeyboardEvent<HTMLElement>) {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") { event.preventDefault(); if (!open) { setOpen(true); setActive(selected); } else setActive((index) => (index + (event.key === "ArrowDown" ? 1 : -1) + options.length) % options.length); }
    else if (event.key === "Home" && open) { event.preventDefault(); setActive(0); }
    else if (event.key === "End" && open) { event.preventDefault(); setActive(options.length - 1); }
    else if ((event.key === "Enter" || event.key === " ") && open) { event.preventDefault(); choose(active); }
    else if (event.key === "Escape" && open) { event.preventDefault(); setOpen(false); root.current?.querySelector<HTMLButtonElement>(".select-trigger")?.focus(); }
    else if (event.key.length === 1 && /[\p{L}\p{N}]/u.test(event.key)) {
      const next = (query + event.key).toLocaleLowerCase(); setQuery(next);
      const match = options.findIndex((option) => option.label.toLocaleLowerCase().startsWith(next));
      if (match >= 0) { setActive(match); if (!open) onChange(options[match].value); }
      window.setTimeout(() => setQuery(""), 800);
    }
  }
  return <div className={`select-control ${className}`} ref={root}>
    <button type="button" className="select-trigger" aria-label={ariaLabel} title={title ?? options[selected]?.label} aria-haspopup="listbox" aria-expanded={open} aria-controls={listId} onClick={() => { setOpen((state) => !state); setActive(selected); }} onKeyDown={keyDown}>
      <span>{options[selected]?.label ?? normalized}</span><ChevronDown size={16} aria-hidden="true" />
    </button>
    {open && <div className="select-popover" id={listId} role="listbox" aria-label={ariaLabel} tabIndex={0} aria-activedescendant={`${listId}-option-${active}`} ref={list} onKeyDown={keyDown}>
      {options.map((option, index) => <div role="option" id={`${listId}-option-${index}`} aria-selected={option.value === normalized} className={index === active ? "active" : ""} key={option.value} onMouseEnter={() => setActive(index)} onClick={() => { choose(index); root.current?.querySelector<HTMLButtonElement>(".select-trigger")?.focus(); }}>{option.label}</div>)}
    </div>}
  </div>;
}
