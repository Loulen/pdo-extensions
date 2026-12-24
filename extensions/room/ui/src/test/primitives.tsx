// The double of the shared design system's primitives (`@pdo/extension-ui`),
// re-exported by extensionUi.tsx: the same as canvas's, a plain and
// accessible rendering with the roles and names of the real module, so that the
// tests stay at the level of behaviour. No style: the real one takes it from the
// core.
import {
  Children,
  cloneElement,
  forwardRef,
  useEffect,
  useId,
  useRef,
  useState,
  type HTMLAttributes,
  type KeyboardEvent,
  type ReactElement,
  type ReactNode,
  type RefObject,
} from "react";
import { createPortal } from "react-dom";
import type {
  Actor,
  AvatarProps,
  ButtonProps,
  ConfirmDialogProps,
  FieldProps,
  IconButtonProps,
  KeyValueRow,
  MenuEntry,
  MenuItem,
  ModalProps,
  PopoverProps,
  SegmentedProps,
  SelectProps,
  StatusShape,
  StatusTone,
  TabItem,
  TextAreaProps,
  TextInputProps,
  ToastKind,
  Tone,
  TooltipProps,
  Icon,
} from "@pdo/extension-ui";

/**
 * What a control greyed for `reason` takes instead of its own handlers, as the
 * real kit does (API 0.23): `aria-disabled`, a click or Enter that does nothing.
 */
function greyedFor(
  reason: string | undefined,
  { onClick, onKeyDown }: Pick<HTMLAttributes<HTMLElement>, "onClick" | "onKeyDown">,
): Pick<HTMLAttributes<HTMLElement>, "onClick" | "onKeyDown" | "aria-disabled"> {
  if (!reason) return { onClick, onKeyDown };
  return {
    "aria-disabled": true,
    onClick: (e) => {
      e.preventDefault();
      e.stopPropagation();
    },
    onKeyDown: (e) => {
      if (e.key === "Enter" || e.key === " ") e.preventDefault();
      onKeyDown?.(e);
    },
  };
}

export const Button = forwardRef<HTMLButtonElement, ButtonProps>(function Button(
  { icon: Icone, tone, size, children, type = "button", disabledReason, onClick, onKeyDown, ...props },
  ref,
) {
  const button = (
    <button ref={ref} type={type} data-tone={tone} data-size={size} {...props} {...greyedFor(disabledReason, { onClick, onKeyDown })}>
      {Icone && <Icone size={14} aria-hidden />}
      {children}
    </button>
  );
  return disabledReason ? <Tooltip label={disabledReason}>{button}</Tooltip> : button;
});

export const IconButton = forwardRef<HTMLButtonElement, IconButtonProps>(function IconButton(
  { icon: Icone, label, kbd, pressed, size, badge, tone, description, disabledReason, type = "button", onClick, onKeyDown, ...props },
  ref,
) {
  return (
    <Tooltip label={label} kbd={kbd} description={disabledReason ?? description}>
      <button
        ref={ref}
        type={type}
        aria-label={label}
        aria-pressed={pressed}
        data-tone={tone}
        data-size={size}
        {...props}
        {...greyedFor(disabledReason, { onClick, onKeyDown })}
      >
        <Icone size={14} aria-hidden />
        {badge ? <span>{badge}</span> : null}
      </button>
    </Tooltip>
  );
});

export function Kbd({ children, title }: { children: ReactNode; title?: string }) {
  return <kbd title={title}>{children}</kbd>;
}

/** Au survol ou au focus de son contrôle, le nom et la touche dans une bulle (`role="tooltip"`). */
export function Tooltip({ label, kbd, description, disabled, children }: TooltipProps) {
  const [ouverte, setOuverte] = useState(false);
  const enfant = Children.only(children) as ReactElement<HTMLAttributes<HTMLElement>>;
  const p = enfant.props;
  const declencheur = cloneElement(enfant, {
    onMouseEnter: (e) => {
      p.onMouseEnter?.(e);
      setOuverte(true);
    },
    onMouseLeave: (e) => {
      p.onMouseLeave?.(e);
      setOuverte(false);
    },
    onFocus: (e) => {
      p.onFocus?.(e);
      setOuverte(true);
    },
    onBlur: (e) => {
      p.onBlur?.(e);
      setOuverte(false);
    },
  });
  return (
    <>
      {declencheur}
      {ouverte &&
        !disabled &&
        createPortal(
          <span role="tooltip">
            {kbd ? `${label} (${kbd})` : label}
            {description && <span>{description}</span>}
          </span>,
          document.body,
        )}
    </>
  );
}

export const TextInput = forwardRef<HTMLInputElement, TextInputProps>(function TextInput({ mono, invalid, small, ...props }, ref) {
  return <input ref={ref} data-mono={mono || undefined} data-small={small || undefined} aria-invalid={invalid || props["aria-invalid"] || undefined} {...props} />;
});

export const TextArea = forwardRef<HTMLTextAreaElement, TextAreaProps>(function TextArea({ mono, invalid, ...props }, ref) {
  return <textarea ref={ref} data-mono={mono || undefined} aria-invalid={invalid || props["aria-invalid"] || undefined} {...props} />;
});

export function Field({ label, help, error, children }: FieldProps) {
  const id = useId();
  const erreur = `${id}-err`;
  return (
    <div>
      <label htmlFor={id} title={help}>
        {label}
      </label>
      {cloneElement(children as ReactElement<Record<string, unknown>>, {
        id,
        invalid: !!error || undefined,
        "aria-describedby": error ? erreur : undefined,
      })}
      {error && (
        <span id={erreur} role="alert">
          {error}
        </span>
      )}
    </div>
  );
}

/**
 * Ferme au clic hors du déclencheur et du panneau, et à Échap. Le panneau est
 * rendu dans un portail, comme le vrai (sa couche flottante, dans `#root`) : un
 * clic dedans remonte l'arbre React, pas celui du DOM.
 */
function useFermeture(ouvert: boolean, fermer: () => void, ref: RefObject<HTMLElement | null>, panneau: RefObject<HTMLElement | null>) {
  useEffect(() => {
    if (!ouvert) return;
    const dehors = (e: PointerEvent) => {
      if (!(e.target instanceof Node)) return;
      if (ref.current?.contains(e.target) || panneau.current?.contains(e.target)) return;
      // Un panneau ouvert depuis celui-ci (un menu dans un popover) en fait partie.
      if (e.target instanceof Element && e.target.closest("[data-couche-double]")) return;
      fermer();
    };
    const echap = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        fermer();
      }
    };
    document.addEventListener("pointerdown", dehors, true);
    document.addEventListener("keydown", echap, true);
    return () => {
      document.removeEventListener("pointerdown", dehors, true);
      document.removeEventListener("keydown", echap, true);
    };
  }, [ouvert, fermer, ref, panneau]);
}

/** Le panneau d'une couche flottante : dans un portail, marqué pour `useFermeture`. */
function Couche({ panneau, children }: { panneau: RefObject<HTMLDivElement | null>; children: ReactNode }) {
  return createPortal(
    <div ref={panneau} data-couche-double="" className="d-pop">
      {children}
    </div>,
    document.body,
  );
}

export function Select<V extends string>({ value, onChange, options, label, placeholder, disabled, className, active }: SelectProps<V>) {
  const [ouvert, setOuvert] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  const panneau = useRef<HTMLDivElement>(null);
  const fermer = () => setOuvert(false);
  useFermeture(ouvert, fermer, ref, panneau);
  const choisie = options.find((o) => o.value === value);
  return (
    <span ref={ref} className={className}>
      <button
        type="button"
        aria-label={label}
        aria-haspopup="listbox"
        aria-expanded={ouvert}
        title={choisie?.label ?? placeholder}
        data-active={active || undefined}
        disabled={disabled}
        onClick={() => setOuvert((o) => !o)}
      >
        {choisie?.label ?? placeholder}
      </button>
      {ouvert && (
        <Couche panneau={panneau}>
        <div role="listbox" aria-label={label}>
          {options.map((o) => (
            <div
              key={o.value}
              role="option"
              aria-selected={o.value === value}
              aria-disabled={o.disabled || undefined}
              title={o.title}
              onClick={() => {
                if (o.disabled) return;
                onChange(o.value);
                fermer();
              }}
            >
              {o.label}
              {o.hint && <span>{o.hint}</span>}
            </div>
          ))}
        </div>
        </Couche>
      )}
    </span>
  );
}

export function Segmented<T extends string>({ items, value, onChange, label, disabled, fill }: SegmentedProps<T>) {
  return (
    <div role="radiogroup" aria-label={label} aria-disabled={disabled || undefined} data-fill={fill || undefined}>
      {items.map((it) => {
        const Icone = it.icon;
        const radio = (
          <button
            key={it.value}
            type="button"
            role="radio"
            aria-checked={it.value === value}
            aria-label={it.label ? undefined : it.title}
            aria-disabled={it.disabledReason ? true : undefined}
            title={it.disabledReason ? undefined : it.title}
            disabled={disabled || it.disabled}
            onClick={() => {
              if (!it.disabledReason) onChange(it.value);
            }}
          >
            {Icone && <Icone size={14} aria-hidden />}
            {it.label}
          </button>
        );
        return it.disabledReason ? (
          <Tooltip key={it.value} label={it.title ?? it.label ?? it.value} description={it.disabledReason}>
            {radio}
          </Tooltip>
        ) : (
          radio
        );
      })}
    </div>
  );
}

export function Switch({ checked, onChange, label, disabled }: { checked: boolean; onChange: (checked: boolean) => void; label: string; disabled?: boolean }) {
  return <button type="button" role="switch" aria-checked={checked} aria-label={label} disabled={disabled} onClick={() => onChange(!checked)} />;
}

export function Checkbox({
  checked,
  onChange,
  label,
  children,
  disabled,
  mixed,
}: {
  checked: boolean;
  onChange: (checked: boolean) => void;
  label: string;
  children?: ReactNode;
  disabled?: boolean;
  mixed?: boolean;
}) {
  return (
    <label>
      <input
        type="checkbox"
        checked={checked}
        aria-checked={mixed ? "mixed" : checked}
        aria-label={children ? undefined : label}
        disabled={disabled}
        onChange={(e) => onChange(e.target.checked)}
      />
      {children}
    </label>
  );
}

export function Popover({ trigger, children, label, className }: PopoverProps) {
  const [ouvert, setOuvert] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  const panneau = useRef<HTMLDivElement>(null);
  const fermer = () => setOuvert(false);
  useFermeture(ouvert, fermer, ref, panneau);
  return (
    <span ref={ref}>
      {trigger({ open: ouvert, toggle: () => setOuvert((o) => !o) })}
      {ouvert && (
        <Couche panneau={panneau}>
          <div role="dialog" aria-label={label} className={className}>
            {typeof children === "function" ? children(fermer) : children}
          </div>
        </Couche>
      )}
    </span>
  );
}

const estItem = (e: MenuEntry): e is MenuItem => !e.kind || e.kind === "item";
const eteint = (it: MenuItem) => !!it.disabled || !!it.disabledReason;

/** Why the greyed entries of `entries` are greyed, each reason once, in order (API 0.23). */
function raisons(entries: readonly MenuEntry[]): string[] {
  const vues: string[] = [];
  for (const e of entries) if (estItem(e) && e.disabledReason && !vues.includes(e.disabledReason)) vues.push(e.disabledReason);
  return vues;
}

function ListeMenu({ entries, label, choisir }: { entries: MenuEntry[]; label: string; choisir: (it: MenuItem) => void }) {
  const [sous, setSous] = useState<number | null>(null);
  return (
    <div role="menu" aria-label={label}>
      {entries.map((e, i) => {
        if (e.kind === "separator") return <div key={i} role="separator" />;
        if (e.kind === "label") return <div key={i} role="presentation">{e.label}</div>;
        if (!estItem(e)) return null;
        const Icone = e.icon;
        return (
          <div key={i}>
            <button
              type="button"
              role={e.radio ? "menuitemradio" : e.checked !== undefined ? "menuitemcheckbox" : "menuitem"}
              aria-checked={e.checked}
              aria-disabled={eteint(e) || undefined}
              aria-haspopup={e.submenu ? "menu" : undefined}
              aria-expanded={e.submenu ? sous === i : undefined}
              data-danger={e.danger || undefined}
              onClick={() => {
                if (eteint(e)) return;
                if (e.submenu) setSous(sous === i ? null : i);
                else choisir(e);
              }}
            >
              {Icone && <Icone size={14} aria-hidden />}
              {e.label}
              {e.hint && <span>{e.hint}</span>}
              {e.kbd && <kbd>{e.kbd}</kbd>}
            </button>
            {e.submenu && sous === i && <ListeMenu entries={e.submenu} label={e.label} choisir={choisir} />}
          </div>
        );
      })}
      {raisons(entries).map((r) => (
        <div key={r} role="note" data-testid="menu-disabled-reason">
          {r}
        </div>
      ))}
    </div>
  );
}

export function Menu({
  trigger,
  entries,
  label,
}: {
  trigger: (p: { open: boolean; toggle: () => void }) => ReactNode;
  entries: MenuEntry[];
  label: string;
  align?: "start" | "end";
}) {
  const [ouvert, setOuvert] = useState(false);
  const ref = useRef<HTMLSpanElement>(null);
  const panneau = useRef<HTMLDivElement>(null);
  const fermer = () => setOuvert(false);
  useFermeture(ouvert, fermer, ref, panneau);
  return (
    <span ref={ref}>
      {trigger({ open: ouvert, toggle: () => setOuvert((o) => !o) })}
      {ouvert && (
        <Couche panneau={panneau}>
          <ListeMenu
            entries={entries}
            label={label}
            choisir={(it) => {
              fermer();
              it.onSelect?.();
            }}
          />
        </Couche>
      )}
    </span>
  );
}

/**
 * Une modale en place (`role="dialog"`) : Échap ferme, Ctrl+Entrée soumet, le
 * focus va au `data-autofocus`. Un clic sur la modale hors de son cadre est le
 * clic sur le fond du vrai `<dialog>` : il ferme, sauf `dismissable={false}`.
 */
export function Modal({ title, titleText, icon, children, footerNote, actions, onClose, dismissable = true, onSubmit, "data-testid": testId }: ModalProps) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const d = ref.current;
    (d?.querySelector<HTMLElement>("[data-autofocus]") ?? d)?.focus();
  }, []);
  const nom = titleText ?? (typeof title === "string" ? title : undefined);
  const touche = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      if (dismissable) onClose();
    } else if (e.key === "Enter" && (e.ctrlKey || e.metaKey) && onSubmit) {
      e.preventDefault();
      onSubmit();
    }
  };
  return (
    <div
      ref={ref}
      role="dialog"
      aria-modal="true"
      aria-label={nom}
      data-testid={testId}
      tabIndex={-1}
      onKeyDown={touche}
      onClick={(e) => {
        if (e.target === e.currentTarget && dismissable) onClose();
      }}
    >
      <header>
        {icon}
        <h2>{title}</h2>
        {dismissable && (
          <button type="button" aria-label="Close" onClick={onClose}>
            ×
          </button>
        )}
      </header>
      <div>{children}</div>
      {(actions || footerNote) && (
        <footer>
          {footerNote}
          {actions}
        </footer>
      )}
    </div>
  );
}

export function ConfirmDialog({ title, consequence, target, actionLabel, cancelLabel = "Cancel", danger, onConfirm, onClose, children }: ConfirmDialogProps) {
  const [failure, setFailure] = useState("");
  // A promise is waited for: its success closes, its failure shows.
  const confirm = () =>
    void Promise.resolve(onConfirm()).then(
      () => onClose(),
      (e: Error) => setFailure(e.message),
    );
  return (
    <Modal
      title={title}
      onClose={onClose}
      onSubmit={confirm}
      actions={
        <>
          <Button onClick={onClose}>{cancelLabel}</Button>
          <Button tone={danger ? "danger" : "primary"} onClick={confirm} data-autofocus="">
            {actionLabel}
          </Button>
        </>
      }
    >
      {consequence && <p>{consequence}</p>}
      {target && <code>{target}</code>}
      {children}
      {failure && <p role="alert">{failure}</p>}
    </Modal>
  );
}

/** Chaque toast demandé, dans l'ordre (le vrai l'affiche dans la pile du core). */
export const toasts: { text: string; kind: ToastKind; title?: string; actionLabel?: string; onAction?: () => void }[] = [];

export function toast(text: string, kind: ToastKind = "info", options: { title?: string; actionLabel?: string; onAction?: () => void } = {}): void {
  toasts.push({ text, kind, ...options });
}

export function Tabs<T extends string>({ items, value, onChange, label }: { items: TabItem<T>[]; value: T; onChange: (value: T) => void; label: string }) {
  return (
    <div role="tablist" aria-label={label}>
      {items.map((it) => (
        <button key={it.value} type="button" role="tab" aria-selected={it.value === value} disabled={it.disabled} onClick={() => onChange(it.value)}>
          {it.label}
          {it.count !== undefined && <span>{it.count}</span>}
        </button>
      ))}
    </div>
  );
}

export function Section({ title, count, aside, closed, children }: { title: string; count?: number; aside?: ReactNode; closed?: boolean; flush?: boolean; children?: ReactNode }) {
  const [ouverte, setOuverte] = useState(!closed);
  return (
    <section aria-label={title}>
      <div>
        <button type="button" aria-expanded={ouverte} onClick={() => setOuverte((o) => !o)}>
          {title}
          {count !== undefined && <span>{count}</span>}
        </button>
        {aside}
      </div>
      {ouverte && children}
    </section>
  );
}

export function KeyValue({ rows }: { rows: KeyValueRow[] }) {
  return (
    <dl>
      {rows.map((r) => (
        <div key={r.k} title={r.tip}>
          <dt>{r.k}</dt>
          <dd>{r.v}</dd>
        </div>
      ))}
    </dl>
  );
}

export function Banner({ tone, title, text, actions, icon: Icone }: { tone: StatusTone; title: string; text?: string; actions?: ReactNode; icon?: Icon }) {
  return (
    <div role={tone === "failed" ? "alert" : "status"} data-tone={tone}>
      {Icone && <Icone size={14} aria-hidden data-banner-icon="" />}
      <strong>{title}</strong>
      {text && <span>{text}</span>}
      {actions}
    </div>
  );
}

export function EmptyState({ icon: Icone, children, action }: { icon: Icon; children: ReactNode; action?: ReactNode; layout?: "center" | "row"; spin?: boolean }) {
  return (
    <div role="status">
      <Icone size={16} aria-hidden />
      <span>{children}</span>
      {action}
    </div>
  );
}

export function Chip({
  children,
  tone = "neutral",
  icon: Icone,
  title,
  onRemove,
  removeLabel = "Remove",
}: {
  children: ReactNode;
  tone?: Tone;
  icon?: Icon;
  mono?: boolean;
  title?: string;
  onRemove?: () => void;
  removeLabel?: string;
}) {
  return (
    <span title={title} data-tone={tone}>
      {Icone && <Icone size={12} aria-hidden />}
      {children}
      {onRemove && (
        <button type="button" aria-label={removeLabel} title={removeLabel} onClick={onRemove}>
          ×
        </button>
      )}
    </span>
  );
}

export function StatusIcon(props: {
  size?: "sm" | "md" | number;
  title?: string;
  kind: "run" | "node" | "tone";
  status: string;
  label?: string;
  shape?: StatusShape | null;
}) {
  const nom = props.title ?? props.label ?? props.status;
  return <span role="img" aria-label={nom} data-status={props.status} data-shape={props.shape ?? undefined} />;
}

// People (API 0.20): the real module's identity (`actorKey`), hue (djb2 of the
// identity on 8 hues) and initials (first and last word), so that a test reads
// which person an avatar draws, and that two surfaces draw it alike.
function cleActor(actor: Actor): string {
  switch (actor.kind) {
    case "local_operator":
      return "local_operator";
    case "agent":
      return `agent:${actor.run_id}/${actor.node_id}`;
    case "trigger":
      return `trigger:${actor.trigger_id}`;
    case "identified":
      return `identified:${actor.namespace}/${actor.id}`;
  }
}

function teinte(name: string, actor?: Actor | null): number {
  let h = 5381;
  for (const c of (actor ? cleActor(actor) : name).trim().toLowerCase()) h = (Math.imul(h, 33) + c.codePointAt(0)!) >>> 0;
  return h % 8;
}

function initialesDe(name: string): string {
  const w = name.trim().split(/\s+/).filter(Boolean);
  const l = w.length > 1 ? [w[0], w[w.length - 1]] : w.slice(0, 1);
  return l.map((m) => [...m][0]?.toUpperCase() ?? "").join("") || "?";
}

export function Avatar({ name, actor, kind, size, src, off, hollow, present, title, ...data }: AvatarProps) {
  const genre = kind ?? (actor?.kind === "agent" ? "agent" : actor?.kind === "trigger" ? "trigger" : "human");
  const nom = title ?? name;
  return (
    <span
      {...data}
      role="img"
      aria-label={nom}
      title={nom}
      data-avatar=""
      data-kind={genre}
      data-size={size ?? 20}
      data-hue={genre === "human" ? teinte(name, actor) : undefined}
      data-off={off || undefined}
      data-hollow={hollow || undefined}
      data-present={present || undefined}
    >
      {genre === "human" && !src ? initialesDe(name) : null}
    </span>
  );
}

export function AvatarStack({ people, size = 16, max = 3, title }: { people: (AvatarProps & { key?: string })[]; size?: 16 | 20 | 24; max?: number; title?: string }) {
  if (people.length === 0) return null;
  const reste = people.slice(max);
  return (
    <span data-avatar-stack="" title={title}>
      {people.slice(0, max).map(({ key, ...p }) => (
        <Avatar key={key ?? (p.actor ? cleActor(p.actor) : p.name)} {...p} size={size} />
      ))}
      {reste.length > 0 && (
        <span role="img" title={reste.map((p) => p.title ?? p.name).join("\n")} aria-label={`${reste.length} more: ${reste.map((p) => p.name).join(", ")}`}>
          +{reste.length}
        </span>
      )}
    </span>
  );
}

export function personColor({ name = "", actor }: { name?: string; actor?: Actor | null }): string {
  return `oklch(var(--av-solid-l) var(--av-solid-c) var(--av-h${teinte(name, actor)}))`;
}
