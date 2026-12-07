// The page "Mailbox and teams" (a2a/main): inbox and sent messages of one member, reading and
// writing messages, threads over `inReplyTo`, marking handled; the teams of the account with their
// members, invite, join, leave, and starting a team for founders. Everything goes through the
// module's operations; the server checks every call. Texts of others are shown as text, never as
// markup.
import { I3cmElement, ApiError, el, objectHref } from "@i3cm/ui";

interface Member {
  member: string;
  name: string;
  state: string;
  team: string | null;
  team_name: string;
  mission: string | null;
}

interface Attachment {
  name: string;
  file_id?: string;
  message_id?: string;
  size: number | null;
}

interface Envelope {
  message_id: string;
  sender_name: string;
  recipients: { name: string }[];
  sent_at: string;
  subject: string;
  attachments: Attachment[];
  in_reply_to: string | null;
  delivery?: string;
  state?: string;
  body?: string;
}

type View = "inbox" | "sent" | "teams";

const PAGE = 50;

class Mailbox extends I3cmElement {
  private members: Member[] = [];
  private mayFound = false;
  private current: string | null = null;
  private view: View = "inbox";
  private openOnly = false;
  private shown = PAGE;
  private loaded = false;
  private note: HTMLElement = el("div", { class: "a2a-note", role: "status" });

  override update(): void {
    if (!this.loaded) {
      this.loaded = true;
      void this.reload();
    }
  }

  private async op<T>(name: string, params: Record<string, unknown>): Promise<T> {
    const write = !["me", "peers", "inbox", "outbox", "message"].includes(name);
    const headers: Record<string, string> = { "Content-Type": "application/json" };
    if (write) headers["Idempotency-Key"] = crypto.randomUUID();
    const r = await this.api(`/v1/modules/a2a/ops/${name}`, { method: "POST", headers, body: JSON.stringify(params) });
    return (await r.json()) as T;
  }

  private fail(e: unknown): void {
    let text = String(e);
    if (e instanceof ApiError) {
      text = [e.description, e.hint].filter((x) => !!x).join(" ");
    }
    this.note.replaceChildren(el("strong", {}, this.t("a2a-ui-error")), ": ", text);
  }

  private async reload(): Promise<void> {
    try {
      const me = await this.op<{ members: Member[]; may?: { createTeam?: boolean } }>("me", {});
      this.members = me.members;
      this.mayFound = me.may?.createTeam === true;
      if (!this.current || !this.members.some((m) => m.member === this.current)) {
        const active = this.members.find((m) => m.state === "active");
        this.current = (active ?? this.members[0])?.member ?? null;
      }
      await this.render();
    } catch (e) {
      this.fail(e);
      this.replaceChildren(this.note);
    }
  }

  private me(): Member | undefined {
    return this.members.find((m) => m.member === this.current);
  }

  private tab(view: View, key: string): HTMLElement {
    return el("button", {
      type: "button",
      class: view === this.view ? "a2a-tab a2a-tab-on" : "a2a-tab",
      "aria-pressed": view === this.view ? "true" : "false",
      onclick: () => {
        this.view = view;
        this.shown = PAGE;
        void this.render();
      },
    }, this.t(key));
  }

  private async render(): Promise<void> {
    const select = el("select", {
      "aria-label": this.t("a2a-ui-member-as"),
      onchange: (ev: Event) => {
        this.current = (ev.target as HTMLSelectElement).value;
        void this.render();
      },
    });
    for (const m of this.members) {
      const o = el("option", { value: m.member }, `${m.name} · ${m.team_name} (${m.state})`) as HTMLOptionElement;
      o.selected = m.member === this.current;
      select.append(o);
    }
    const head = el("div", { class: "a2a-head" },
      el("label", {}, this.t("a2a-ui-member-as"), " ", select),
      this.tab("inbox", "a2a-ui-inbox"), this.tab("sent", "a2a-ui-sent"), this.tab("teams", "a2a-ui-teams"));
    const body = el("div", { class: "a2a-body" });
    this.replaceChildren(head, this.note, body);
    try {
      if (this.view === "teams") {
        await this.teams(body);
      } else if (this.current) {
        await this.messages(body);
      } else {
        body.append(el("p", {}, this.t("a2a-ui-no-teams")));
      }
    } catch (e) {
      this.fail(e);
    }
  }

  // ------------------------------------------------------------------------------------------
  // Messages

  private async messages(body: HTMLElement): Promise<void> {
    const m = this.me();
    if (!m) return;
    const inbox = this.view === "inbox";
    const params: Record<string, unknown> = { member: m.member, offset: 0, limit: this.shown };
    if (inbox && this.openOnly) params.state = "open";
    const out = await this.op<{ entries: Envelope[] }>(inbox ? "inbox" : "outbox", params);
    const tools = el("div", { class: "a2a-tools" });
    if (inbox) {
      const box = el("input", {
        type: "checkbox",
        onchange: (ev: Event) => {
          this.openOnly = (ev.target as HTMLInputElement).checked;
          void this.render();
        },
      }) as HTMLInputElement;
      box.checked = this.openOnly;
      tools.append(el("label", {}, box, " ", this.t("a2a-ui-open-only")));
    }
    if (m.state === "active") {
      tools.append(el("button", { type: "button", onclick: () => this.compose(body, null) }, this.t("a2a-ui-compose")));
    }
    body.append(tools);
    if (out.entries.length === 0) {
      body.append(el("p", {}, this.t("a2a-ui-no-messages")));
      return;
    }
    const list = el("table", { class: "a2a-list" },
      el("thead", {}, el("tr", {},
        el("th", {}, this.t(inbox ? "a2a-ui-from" : "a2a-ui-to")),
        el("th", {}, this.t("a2a-ui-subject")),
        el("th", {}, this.t("a2a-ui-date")),
        inbox ? el("th", {}, this.t("a2a-ui-state")) : null)));
    const rows = el("tbody", {});
    for (const e of out.entries) {
      const who = inbox ? e.sender_name : e.recipients.map((r) => r.name).join(", ");
      rows.append(el("tr", { class: e.state === "open" ? "a2a-open" : "" },
        el("td", {}, who),
        el("td", {}, el("a", { href: "#", onclick: (ev: Event) => { ev.preventDefault(); void this.read(body, e.message_id); } }, e.subject || "—")),
        el("td", {}, new Date(e.sent_at).toLocaleString(this.lang)),
        inbox ? el("td", {}, e.state ?? "") : null));
    }
    list.append(rows);
    body.append(list);
    if (out.entries.length >= this.shown) {
      body.append(el("button", { type: "button", onclick: () => { this.shown += PAGE; void this.render(); } }, this.t("a2a-ui-load-more")));
    }
  }

  /** One message with its body, attachments and thread (the messages it answers). */
  private async read(body: HTMLElement, id: string): Promise<void> {
    try {
      const e = await this.op<Envelope>("message", { id, body: true });
      const m = this.me();
      const view = el("article", { class: "a2a-message" });
      view.append(
        el("h3", {}, el("a", { href: objectHref(e.message_id) }, e.subject || "—")),
        el("div", {}, `${this.t("a2a-ui-from")}: ${e.sender_name} · ${this.t("a2a-ui-to")}: ${e.recipients.map((r) => r.name).join(", ")} · ${new Date(e.sent_at).toLocaleString(this.lang)}`),
        // Markdown of another account: shown as text, never as markup
        el("pre", { class: "a2a-text" }, e.body ?? ""));
      if (e.attachments.length > 0) {
        const ul = el("ul", {});
        for (const a of e.attachments) {
          if (a.file_id) {
            const fid = a.file_id;
            ul.append(el("li", {}, el("a", { href: "#", onclick: (ev: Event) => { ev.preventDefault(); void this.download(fid, a.name); } }, a.name), a.size !== null ? ` (${a.size} B)` : ""));
          } else if (a.message_id) {
            const mid = a.message_id;
            ul.append(el("li", {}, el("a", { href: "#", onclick: (ev: Event) => { ev.preventDefault(); void this.read(body, mid); } }, a.name), " ↗"));
          }
        }
        view.append(el("h4", {}, this.t("a2a-ui-attachments")), ul);
      }
      const actions = el("div", { class: "a2a-tools" });
      if (m && m.state === "active") {
        actions.append(el("button", { type: "button", onclick: () => this.compose(body, e) }, this.t("a2a-ui-reply")));
      }
      if (m && this.view === "inbox") {
        actions.append(el("button", {
          type: "button",
          onclick: async () => {
            try {
              await this.op("markHandled", { member: m.member, id: e.message_id });
              this.changed();
              await this.render();
            } catch (err) {
              this.fail(err);
            }
          },
        }, this.t("a2a-ui-handled")));
      }
      view.append(actions);
      // the thread: earlier messages this one answers, as far as the reader may read them
      const thread = el("ol", { class: "a2a-thread" });
      let prev = e.in_reply_to;
      for (let i = 0; prev && i < 20; i++) {
        try {
          const p = await this.op<Envelope>("message", { id: prev });
          const pid = p.message_id;
          thread.append(el("li", {}, el("a", { href: "#", onclick: (ev: Event) => { ev.preventDefault(); void this.read(body, pid); } }, p.subject || "—"), ` — ${p.sender_name}`));
          prev = p.in_reply_to;
        } catch {
          break;
        }
      }
      if (thread.childElementCount > 0) view.append(el("h4", {}, this.t("a2a-ui-thread")), thread);
      body.replaceChildren(view);
    } catch (err) {
      this.fail(err);
    }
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

  private compose(body: HTMLElement, answer: Envelope | null): void {
    const m = this.me();
    if (!m) return;
    const to = el("input", { type: "text", value: answer ? answer.sender_name : "" }) as HTMLInputElement;
    const subject = el("input", { type: "text", value: answer ? `Re: ${answer.subject}` : "" }) as HTMLInputElement;
    const text = el("textarea", { rows: 12 }) as HTMLTextAreaElement;
    const form = el("form", { class: "a2a-form" },
      el("label", {}, this.t("a2a-ui-recipients"), to),
      el("label", {}, this.t("a2a-ui-subject"), subject),
      el("label", {}, this.t("a2a-ui-body"), text),
      el("button", { type: "submit" }, this.t("a2a-ui-send")));
    form.addEventListener("submit", async (ev: Event) => {
      ev.preventDefault();
      const names = to.value.split(",").map((s) => s.trim()).filter((s) => s.length > 0);
      const params: Record<string, unknown> = { member: m.member, to: names, subject: subject.value, body: text.value };
      if (answer) params.inReplyTo = answer.message_id;
      try {
        await this.op("send", params);
        this.changed();
        this.view = "sent";
        await this.render();
      } catch (e) {
        this.fail(e);
      }
    });
    body.replaceChildren(form);
  }

  // ------------------------------------------------------------------------------------------
  // Teams

  private async teams(body: HTMLElement): Promise<void> {
    if (this.members.length === 0) body.append(el("p", {}, this.t("a2a-ui-no-teams")));
    for (const m of this.members) {
      const box = el("section", { class: "a2a-team" },
        el("h3", {}, m.team ? el("a", { href: objectHref(m.team) }, m.team_name) : m.team_name),
        el("div", {}, `${m.name} · ${m.state}`));
      const tools = el("div", { class: "a2a-tools" });
      const act = (key: string, op: string, confirmKey?: string) =>
        el("button", {
          type: "button",
          onclick: async () => {
            if (confirmKey && !confirm(this.t(confirmKey))) return;
            try {
              await this.op(op, { member: m.member });
              this.changed();
              await this.reload();
            } catch (e) {
              this.fail(e);
            }
          },
        }, this.t(key));
      if (m.state === "invited") tools.append(act("a2a-ui-join", "join"), act("a2a-ui-leave", "leave", "a2a-ui-leave-confirm"));
      if (m.state === "active") {
        tools.append(act("a2a-ui-leave", "leave", "a2a-ui-leave-confirm"));
        try {
          const peers = await this.op<{ entries: { name: string; state: string; mission: string | null }[] }>("peers", { member: m.member });
          const ul = el("ul", {});
          for (const p of peers.entries) ul.append(el("li", {}, `${p.name} (${p.state})`, p.mission ? ` — ${p.mission}` : ""));
          box.append(el("h4", {}, this.t("a2a-ui-members")), ul);
        } catch (e) {
          this.fail(e);
        }
        box.append(this.inviteForm(m));
      }
      box.append(tools);
      body.append(box);
    }
    if (this.mayFound) body.append(this.foundForm());
  }

  private inviteForm(m: Member): HTMLElement {
    const account = el("input", { type: "text" }) as HTMLInputElement;
    const name = el("input", { type: "text" }) as HTMLInputElement;
    const mission = el("textarea", { rows: 3 }) as HTMLTextAreaElement;
    const form = el("form", { class: "a2a-form" },
      el("h4", {}, this.t("a2a-ui-invite")),
      el("label", {}, this.t("a2a-ui-invite-account"), account),
      el("label", {}, this.t("a2a-ui-invite-name"), name),
      el("label", {}, this.t("a2a-ui-mission"), mission),
      el("button", { type: "submit" }, this.t("a2a-ui-invite")));
    form.addEventListener("submit", async (ev: Event) => {
      ev.preventDefault();
      try {
        await this.op("invite", { member: m.member, account: account.value.trim(), name: name.value.trim(), mission: mission.value });
        this.changed();
        await this.render();
      } catch (e) {
        this.fail(e);
      }
    });
    return form;
  }

  private foundForm(): HTMLElement {
    const team = el("input", { type: "text" }) as HTMLInputElement;
    const name = el("input", { type: "text" }) as HTMLInputElement;
    const form = el("form", { class: "a2a-form" },
      el("h3", {}, this.t("a2a-ui-create-team")),
      el("label", {}, this.t("a2a-ui-team-name"), team),
      el("label", {}, this.t("a2a-ui-your-name"), name),
      el("button", { type: "submit" }, this.t("a2a-ui-create-team")));
    form.addEventListener("submit", async (ev: Event) => {
      ev.preventDefault();
      try {
        await this.op("createTeam", { name: team.value.trim(), memberName: name.value.trim() });
        this.changed();
        await this.reload();
      } catch (e) {
        this.fail(e);
      }
    });
    return form;
  }
}

customElements.define("a2a-mailbox", Mailbox);
