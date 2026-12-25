import { useEffect, useId, useLayoutEffect, useRef, useState, type ButtonHTMLAttributes, type ReactNode } from "react";
import { type SelectedValue, type Category, DATE_PATTERNS, parseDate, formatDate, isEmail, useDateFormat } from "./api";

export const FORM_ERROR = "Có lỗi nhập liệu, vui lòng kiểm tra lại các ô viền đỏ.";

/** `danger`: actions that are hard to undo, such as deleting; the title gets a light red background. */
export function Modal(p: { title: string; danger?: boolean; width?: number; onClose: () => void; keepOnEscape?: boolean; error?: string; children: ReactNode; actions: ReactNode }) {
  const ref = useRef<HTMLDialogElement>(null);
  useEffect(() => {
    ref.current?.showModal();
  }, []);
  return (
    <dialog
      ref={ref}
      style={{ width: p.width ?? 480 }}
      aria-label={p.title}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.preventDefault();
          if (!p.keepOnEscape) p.onClose();
        }
      }}
      onCancel={(e) => e.preventDefault()}
    >
      <h2 className={p.danger ? "danger" : ""}>{p.title}</h2>
      <div className="modal-body">{p.children}</div>
      <div className="modal-footer">
        <FormError error={p.error} />
        {p.actions}
      </div>
    </dialog>
  );
}

/** Button with a spinner, disabled while working. */
export function Button({ loading, className = "", disabled, children, ...p }: ButtonHTMLAttributes<HTMLButtonElement> & { loading?: boolean }) {
  return (
    <button {...p} className={`${className}${loading ? " busy" : ""}`} disabled={disabled || loading} aria-busy={loading}>
      {loading && <span className="spinner" aria-hidden />}
      {children}
    </button>
  );
}

/** General error line right above the save button. */
export const FormError = ({ error }: { error?: string }) => (error ? <p className="form-error" role="alert">{error}</p> : null);

/**
 * Panel opened from a button: filters, check lists. Use it for every temporary panel.
 * It is shown in the browser's top layer, so tables, sticky rows and dialogs never cover it.
 * Closes on Escape or a click outside, then returns focus to the button.
 */
export function Popover(p: { anchor: HTMLElement; onClose: () => void; label: string; className?: string; matchWidth?: boolean; children: ReactNode }) {
  const layerRef = useRef<HTMLDivElement>(null);
  const [style] = useState(() => {
    const r = p.anchor.getBoundingClientRect();
    const below = window.innerHeight - r.bottom - 16;
    const above = r.top - 16;
    // Opens upwards only when there is little room below.
    const vertical = below < 200 && above > below
      ? { bottom: window.innerHeight - r.top + 4, maxHeight: above }
      : { top: r.bottom + 4, maxHeight: below };
    const width = p.matchWidth ? r.width : 240;
    return { ...vertical, width, left: Math.max(8, Math.min(r.left, window.innerWidth - width - 10)) };
  });
  useLayoutEffect(() => {
    const layer = layerRef.current!;
    if (!layer.matches(":popover-open")) layer.showPopover();
    layer.querySelector("input")?.focus();
  }, []);
  const close = () => {
    p.onClose();
    p.anchor.focus();
  };
  return (
    <div
      ref={layerRef}
      popover="manual"
      className="overlay"
      onClick={(e) => e.target === e.currentTarget && close()}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.preventDefault();
        e.stopPropagation();
        close();
      }}
    >
      <div className={`popover ${p.className ?? ""}`} role="group" aria-label={p.label} style={style}>{p.children}</div>
    </div>
  );
}

/** Label, input and the error right below. The input gets a red border on error. */
export function Field(p: { label: string; required?: boolean; hint?: ReactNode; error?: string; fullWidth?: boolean; children: ReactNode }) {
  return (
    <label className={`field${p.fullWidth ? " full-width" : ""}${p.error ? " invalid" : ""}`}>
      <span>{p.label}{p.required && <b className="required-mark"> *</b>}</span>
      {p.children}
      {p.error ? <small className="error">{p.error}</small> : p.hint && <small>{p.hint}</small>}
    </label>
  );
}

/** Focuses the first invalid input after pressing save. */
export const focusFirstInvalid = () =>
  setTimeout(() => {
    const o = document.querySelector<HTMLElement>(".invalid input, .invalid textarea, input[aria-invalid=true]");
    o?.focus();
    o?.scrollIntoView({ block: "center" });
  });

/** Date typed in the chosen format, with a calendar button. Invalid text shows its own error on blur. */
export function DateInput(p: { value: string | null; onChange: (iso: string | null) => void; onInvalidChange?: (invalid: boolean) => void; label?: string; missing?: boolean }) {
  const k = useDateFormat();
  const [text, setText] = useState(formatDate(p.value, k));
  const [invalid, setInvalid] = useState(false);
  const [touched, setTouched] = useState(false);
  const pickerRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    // Rewrite the input when the value changes from outside (calendar, defaults).
    if (p.value && parseDate(text, k) !== p.value) {
      setText(formatDate(p.value, k));
      notify(false);
    }
  }, [p.value, k]);
  const notify = (s: boolean) => {
    setInvalid(s);
    p.onInvalidChange?.(s);
  };
  const showError = invalid && touched;
  return (
    <span className="date-field">
      <span className="date-input">
        <input
          aria-label={p.label}
          aria-invalid={showError || p.missing}
          placeholder={DATE_PATTERNS[k]}
          value={text}
          onChange={(e) => {
            const s = e.target.value;
            setText(s);
            const iso = parseDate(s, k);
            notify(!!s.trim() && !iso);
            p.onChange(iso);
          }}
          onBlur={() => setTouched(true)}
        />
        <button type="button" className="calendar-button" aria-label="Chọn từ lịch" onClick={() => pickerRef.current?.showPicker()}>
          <svg width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.4">
            <rect x="2" y="3" width="12" height="11" rx="1.5" />
            <path d="M2 6.5h12M5 1.5v3M11 1.5v3" />
          </svg>
        </button>
        <input
          ref={pickerRef}
          type="date"
          className="hidden-date"
          tabIndex={-1}
          aria-hidden
          value={p.value ?? ""}
          onChange={(e) => {
            if (!e.target.value) return;
            setText(formatDate(e.target.value, k));
            notify(false);
            p.onChange(e.target.value);
          }}
        />
      </span>
      {showError && <small className="error">Ngày không hợp lệ, nhập theo dạng {DATE_PATTERNS[k]}</small>}
    </span>
  );
}

/**
 * Time input. Only reads its initial value: writing `value` back after each key makes the browser
 * forget the digit just typed, turning 12 into 02. To change it from outside, remount with another `key`.
 */
export function TimeInput(p: { initial: string; onChange: (time: string) => void; label: string; missing?: boolean }) {
  const [initialValue] = useState(p.initial);
  return (
    <input type="time" aria-label={p.label} aria-invalid={p.missing} defaultValue={initialValue} onChange={(e) => p.onChange(e.target.value.slice(0, 5))} />
  );
}

/**
 * Category input: a select for single mode, a check list for multiple mode.
 */
export function CategoryInput(p: { label: string; category?: Category; value: SelectedValue[]; onChange: (list: SelectedValue[]) => void }) {
  const id = useId();
  const [anchor, setAnchor] = useState<HTMLElement | null>(null);
  const isSelected = (x: SelectedValue) => p.value.some((y) => y.id === x.id);
  const text = p.value.map((x) => x.name).join("; ");
  const options = p.category?.values ?? [];
  // Current values must show even before the category has loaded.
  const list: SelectedValue[] = [...options.map(({ id, name }) => ({ id, name })), ...p.value.filter((x) => !options.some((g) => g.id === x.id))];
  const emptyHint = p.category && !list.length && <small>Chưa có giá trị nào, thêm ở trang Danh mục.</small>;
  if (!p.category?.multiple)
    return (
      <div className="field">
        <label htmlFor={id}>{p.label}</label>
        <select id={id} value={p.value[0]?.id ?? ""} onChange={(e) => p.onChange(list.filter((x) => String(x.id) === e.target.value))}>
          <option value="">Chưa chọn</option>
          {list.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
        </select>
        {emptyHint}
      </div>
    );
  return (
    <div className="field">
      <label htmlFor={id}>{p.label}</label>
      <button
        type="button"
        id={id}
        className="select-button"
        aria-expanded={!!anchor}
        title={text}
        onClick={(e) => setAnchor(e.currentTarget)}
      >
        <span className={text ? "" : "placeholder"}>{text || "Chưa chọn"}</span>
        <svg width="10" height="6" viewBox="0 0 10 6" aria-hidden><path d="M1 1l4 4 4-4" /></svg>
      </button>
      {emptyHint}
      {anchor && list.length > 0 && (
        <Popover anchor={anchor} onClose={() => setAnchor(null)} label={p.label} className="check-list" matchWidth>
          {list.map((x) => (
            <label key={x.id}>
              <input
                type="checkbox"
                checked={isSelected(x)}
                onChange={(e) => p.onChange(list.filter((y) => (y === x ? e.target.checked : isSelected(y))))}
              />
              {x.name}
            </label>
          ))}
        </Popover>
      )}
    </div>
  );
}

export function EmailInput(p: { label: string; hint?: ReactNode; error?: string; value: string[]; onChange: (list: string[]) => void; onInvalidChange: (invalid: boolean) => void }) {
  const id = useId();
  const [text, setText] = useState("");
  const [invalid, setInvalid] = useState("");
  const add = (s: string) => {
    const list = s.split(/[\s,;]+/).filter(Boolean);
    const rejected = list.filter((e) => !isEmail(e));
    const next = [...p.value];
    for (const e of list)
      if (isEmail(e) && !next.some((x) => x.toLowerCase() === e.toLowerCase())) next.push(e);
    if (next.length !== p.value.length) p.onChange(next);
    setText(rejected.join(" "));
    setInvalid(rejected.length ? `Email không hợp lệ: ${rejected.join(", ")}` : "");
    p.onInvalidChange(rejected.length > 0);
  };
  const error = invalid || p.error;
  return (
    <div className={error ? "field invalid" : "field"}>
      <label htmlFor={id}>{p.label}</label>
      <div className="email-input">
        {p.value.map((e) => (
          <span className="tag" key={e}>
            {e}
            <button type="button" aria-label={`Bỏ ${e}`} onClick={() => p.onChange(p.value.filter((x) => x !== e))}>×</button>
          </span>
        ))}
        <input
          id={id}
          value={text}
          placeholder={p.value.length ? "Thêm email" : "Nhập email rồi nhấn Enter"}
          onChange={(e) => {
            setText(e.target.value);
            setInvalid("");
            p.onInvalidChange(false);
          }}
          onKeyDown={(e) => {
            if (["Enter", ",", ";"].includes(e.key)) {
              e.preventDefault();
              add(text);
            } else if (e.key === "Backspace" && !text) p.onChange(p.value.slice(0, -1));
          }}
          onBlur={() => add(text)}
        />
      </div>
      {error ? <small className="error">{error}</small> : p.hint && <small>{p.hint}</small>}
    </div>
  );
}
