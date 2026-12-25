// Shared by the pages of the module: calling its operations, showing refusals, and showing a
// message for reading. Texts of others are shown as text, never as markup.
import { I3cmElement, ApiError, el, objectHref } from "@i3cm/ui";

export interface Attachment {
  name: string;
  file_id?: string;
  message_id?: string;
  size: number | null;
}

export interface Envelope {
  message_id: string;
  sender_name: string;
  recipients: { name: string }[];
  sent_at: string;
  subject: string;
  attachments: Attachment[];
  in_reply_to: string | null;
  /** The message is a card. */
  card?: { key: string; kind: "question" | "info" };
  delivery?: string;
  state?: string;
  body?: string;
}

/** An entry of `agents`; `agent` is null for an account an administrator made, `account` once the
 * account of a removed agent was released or deleted. */
export interface Agent {
  agent: string | null;
  member: string;
  account: string | null;
  name: string;
  team: string;
  removed: boolean;
  released: boolean;
  active: boolean;
  deactivatedBy?: string | null;
  sponsor: { account: string; member: string | null; name: string | null } | null;
  mailbox?: string;
  openRequests: number;
  redeemedAt?: string | null;
  attemptsAfterUse?: number | null;
  tokens?: number | null;
  tokenExpires?: string | null;
  lastUsed?: string | null;
  may: { issueCode: boolean; removeAgent: boolean; transferSponsor: boolean; releaseAccount: boolean };
}

/** An entry of `requests`. */
export interface RightsRequest {
  request: string;
  agent: string;
  profile: string;
  roomId: string;
  note: string | null;
  state: "open" | "approved" | "denied" | "withdrawn";
  decidedAt: string | null;
  reason: string | null;
  assignmentId: string | null;
  effective: true | null;
  may: { decide: boolean; withdraw: boolean; revokeRights: boolean };
}

/** The most entries a data source gives at once. */
const WINDOW = 100;

/** Rows a list shows at first and adds with "Load more". */
export const PAGE = 50;

const DATA_SOURCES = ["me", "peers", "inbox", "outbox", "message", "agents", "requests", "cards", "card"];

/** What goes on a command line as it is; anything else is put in single quotes. */
const PLAIN = /^[A-Za-z0-9_=.:/-]+$/;

/** The call of an operation for the command line. The program takes a value as JSON when it parses,
 * so a name such as `true` or `42` is given as a JSON string. */
export function command(operation: string, params: Record<string, string>): string {
  const words = ["i3cm", "op", "a2a", operation];
  for (const [key, value] of Object.entries(params)) {
    let given = value;
    try {
      JSON.parse(value);
      given = JSON.stringify(value);
    } catch {
      // no JSON: taken as the string it is
    }
    const word = `${key}=${given}`;
    words.push("--param", PLAIN.test(word) ? word : `'${word.replaceAll("'", "'\\''")}'`);
  }
  return words.join(" ");
}

export class A2aElement extends I3cmElement {
  protected note: HTMLElement = el("div", { class: "a2a-note", role: "status" });

  protected async op<T>(name: string, params: Record<string, unknown>): Promise<T> {
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (!DATA_SOURCES.includes(name)) headers["Idempotency-Key"] = crypto.randomUUID();
    const r = await this.api(`/v1/modules/a2a/ops/${name}`, { method: "POST", headers, body: JSON.stringify(params) });
    return (await r.json()) as T;
  }

  protected fail(e: unknown): void {
    let text = String(e);
    if (e instanceof ApiError) {
      text = [e.description, e.hint].filter((x) => !!x).join(" ");
    }
    this.note.replaceChildren(el("strong", {}, this.t("a2a-ui-error")), ": ", text);
  }

  protected when(at: string | null | undefined): string {
    return at ? new Date(at).toLocaleString(this.lang) : "—";
  }

  /** A link that runs `action` instead of leading anywhere. */
  protected link(text: string, action: () => void): HTMLElement {
    return el("a", { href: "#", onclick: (ev: Event) => { ev.preventDefault(); action(); } }, text);
  }

  protected button(key: string, action: () => void | Promise<void>): HTMLElement {
    return el("button", { type: "button", onclick: () => { void action(); } }, this.t(key));
  }

  /** The call of an operation the browser cannot start, to be copied to a command line. */
  protected commandBox(operation: string, params: Record<string, string>): HTMLElement {
    const text = command(operation, params);
    return el("div", { class: "a2a-command" },
      el("pre", {}, el("code", {}, text)),
      this.button("a2a-ui-copy", async () => {
        try {
          await navigator.clipboard.writeText(text);
          this.note.textContent = this.t("a2a-ui-copied");
        } catch (e) {
          this.fail(e);
        }
      }),
      el("p", {}, this.t("a2a-ui-command-token")));
  }

  /** The names of the rooms above and of a room, or "unknown room" when the caller does not read it. */
  protected async roomName(id: string): Promise<string> {
    try {
      const r = await this.api(`/v1/rooms/${encodeURIComponent(id)}/path`);
      return ((await r.json()) as { displayName: string }[]).map((x) => x.displayName).join(" / ");
    } catch {
      return this.t("a2a-ui-unknown-room");
    }
  }

  /** Every entry of a data source, window by window. */
  protected async all<T>(name: string, params: Record<string, unknown>): Promise<T[]> {
    const out: T[] = [];
    for (;;) {
      const { entries } = await this.op<{ entries: T[] }>(name, { ...params, offset: out.length, limit: WINDOW });
      out.push(...entries);
      if (entries.length < WINDOW) return out;
    }
  }

  /** Runs a writing operation, then shows the page again. */
  protected async act(run: () => Promise<unknown>, again: () => Promise<void>): Promise<void> {
    this.note.replaceChildren();
    try {
      await run();
      this.changed();
      await again();
    } catch (e) {
      this.fail(e);
    }
  }

  /** What stands at an agent beside its name: its account released, removed, or its account switched off
   * and by whom. */
  protected marks(a: Agent): string {
    if (a.released) return this.t("a2a-ui-released");
    if (a.removed) return this.t("a2a-ui-removed");
    return a.active ? "" : this.t("a2a-ui-switched-off", { by: this.t(`a2a-ui-by-${a.deactivatedBy || "admin"}`) });
  }

  /** What the kernel knows about an agent's access. */
  protected access(a: Agent): HTMLElement {
    const row = (key: string, value: string | number | null | undefined) => [el("dt", {}, this.t(key)), el("dd", {}, String(value ?? "—"))];
    return el("dl", { class: "a2a-facts" },
      ...row("a2a-ui-redeemed-at", this.when(a.redeemedAt)),
      ...row("a2a-ui-attempts", a.attemptsAfterUse),
      ...row("a2a-ui-tokens", a.tokens),
      ...row("a2a-ui-last-used", this.when(a.lastUsed)),
      ...row("a2a-ui-token-expires", this.when(a.tokenExpires)));
  }

  /** What marks a card among other messages: its key and whether it asks or informs. */
  protected cardMark(e: Pick<Envelope, "card">): HTMLElement | null {
    return e.card
      ? el("div", { class: "a2a-card" }, `${this.t("a2a-Card-name", { key: e.card.key })} · ${this.t(`a2a-Card-kind-${e.card.kind}`)}`)
      : null;
  }

  /** Envelope, body and attachments of a message; `read` opens a message that is attached. */
  protected messageView(e: Envelope, read: (id: string) => void): HTMLElement {
    const view = el("article", { class: "a2a-message" });
    view.append(
      el("h3", {}, el("a", { href: objectHref(e.message_id) }, e.subject || "—")),
      this.cardMark(e) ?? "",
      el("div", {}, `${this.t("a2a-ui-from")}: ${e.sender_name} · ${this.t("a2a-ui-to")}: ${e.recipients.map((r) => r.name).join(", ")} · ${this.when(e.sent_at)}`),
      // Markdown of another account: shown as text, never as markup
      el("pre", { class: "a2a-text" }, e.body ?? ""));
    if (e.attachments.length > 0) {
      const ul = el("ul", {});
      for (const a of e.attachments) {
        if (a.file_id) {
          const fid = a.file_id;
          ul.append(el("li", {}, this.link(a.name, () => void this.download(fid, a.name)), a.size !== null ? ` (${a.size} B)` : ""));
        } else if (a.message_id) {
          const mid = a.message_id;
          ul.append(el("li", {}, this.link(a.name, () => read(mid)), " ↗"));
        }
      }
      view.append(el("h4", {}, this.t("a2a-ui-attachments")), ul);
    }
    return view;
  }

  private async download(id: string, name: string): Promise<void> {
    try {
      const r = await this.api(`/v1/objects/${encodeURIComponent(id)}/content`);
      const url = URL.createObjectURL(await r.blob());
      const a = el("a", { href: url, download: name }) as HTMLAnchorElement;
      a.click();
      setTimeout(() => URL.revokeObjectURL(url), 60_000);
    } catch (e) {
      this.fail(e);
    }
  }
}
