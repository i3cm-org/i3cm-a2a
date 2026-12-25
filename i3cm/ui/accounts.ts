// The page "Agent accounts" (a2a/accounts), for tenant administrators: every agent of the module with
// its sponsor, its access and its rights. An administrator ends rights here, removes agents and releases
// the accounts of removed ones; passing an agent to another sponsor runs on a command line only.
import { el, objectHref } from "@i3cm/ui";
import { A2aElement, type Agent, type RightsRequest } from "./common.ts";

interface Assignment {
  id: string;
  profile: string;
  room: string | null;
}

/** What the module itself gives an agent and what keeps it working. The profile tells it, not the
 * origin of the assignment: the kernel names the module there for every right a sponsor approved,
 * too. */
const OWN = ["a2a:mailbox", "a2a:agentSelf"];

const LIMIT = 50;

class Accounts extends A2aElement {
  private loaded = false;
  private shown: Agent[] = [];
  /** The accounts released on this page, by agent: the module does not know them any more. */
  private released = new Map<string, string>();

  override update(): void {
    if (!this.loaded) {
      this.loaded = true;
      void this.reload();
    }
  }

  private async reload(): Promise<void> {
    this.shown = [];
    await this.more();
  }

  private async more(): Promise<void> {
    try {
      const { entries } = await this.op<{ entries: Agent[] }>("agents", { offset: this.shown.length, limit: LIMIT });
      this.shown.push(...entries);
      this.replaceChildren(this.note);
      if (this.shown.length === 0) this.append(el("p", {}, this.t("a2a-ui-no-accounts")));
      for (const a of this.shown) this.append(this.account(a));
      if (entries.length === LIMIT) this.append(this.button("a2a-ui-load-more", () => this.more()));
    } catch (e) {
      this.fail(e);
      if (!this.contains(this.note)) this.replaceChildren(this.note);
    }
  }

  private account(a: Agent): HTMLElement {
    const marks = this.marks(a);
    const box = el("section", { class: "a2a-agent" }, el("h3", {}, a.name, marks ? ` · ${marks}` : ""));
    if (!a.agent) {
      // made and invited by an administrator, without a sponsor: shown only
      box.append(el("p", {}, this.t("a2a-ui-account-unsponsored")));
      return box;
    }
    const id = a.agent;
    if (a.released || !a.account) {
      const account = this.released.get(id);
      if (account) box.append(el("p", {}, el("a", { href: objectHref(account) }, this.t("a2a-ui-delete-account"))));
      return box;
    }
    const account = a.account;
    const sponsor = a.sponsor ? (a.sponsor.name ?? a.sponsor.account) : this.t("a2a-ui-no-sponsor");
    box.append(el("p", {}, `${this.t("a2a-ui-sponsor")}: ${sponsor}`), this.access(a));
    if (!a.removed && !a.active && (a.deactivatedBy === "sponsor" || a.deactivatedBy === "admin")) {
      box.append(el("p", {}, el("a", { href: objectHref(account) }, this.t("a2a-ui-open-account"))));
    }
    if (a.removed) box.append(el("p", {}, this.t("a2a-ui-removed-rights")));
    const rights = el("div", {});
    const tools = el("div", { class: "a2a-tools" }, this.button("a2a-ui-rights", () => this.rights(a, account, rights)));
    if (a.may.removeAgent) {
      tools.append(this.button("a2a-ui-remove", async () => {
        if (!confirm(this.t("a2a-ui-remove-confirm", { name: a.name }))) return;
        await this.act(() => this.op("removeAgent", { agent: id }), () => this.reload());
      }));
    }
    if (a.may.releaseAccount) {
      tools.append(this.button("a2a-ui-release", async () => {
        if (!confirm(this.t("a2a-ui-release-confirm", { name: a.name, login: await this.login(account) }))) return;
        await this.act(async () => {
          const r = await this.op<{ account: string }>("releaseAccount", { account });
          this.released.set(id, r.account);
        }, () => this.reload());
      }));
    }
    box.append(tools, rights);
    if (a.may.transferSponsor) {
      box.append(el("details", {}, el("summary", {}, this.t("a2a-ui-transfer")),
        el("p", {}, this.t("a2a-ui-transfer-hint")),
        this.commandBox("transferSponsor", { agent: id, sponsor: `<${this.t("a2a-ui-new-sponsor")}>` })));
    }
    return box;
  }

  /** The login of an account, or its id when it cannot be read: the command line takes both. */
  private async login(account: string): Promise<string> {
    try {
      const o = (await (await this.api(`/v1/objects/${encodeURIComponent(account)}`)).json()) as { parts: { attributes: Record<string, unknown> }[] };
      return String(o.parts.map((p) => p.attributes.login).find((l) => l) ?? account);
    } catch {
      return account;
    }
  }

  /** The rights of an agent's account. What a request gave ends with the module's operation, any
   * other assignment with the kernel's; the module's own keep the agent working and stay. */
  private async rights(a: Agent, account: string, into: HTMLElement): Promise<void> {
    try {
      const r = await this.api(`/v1/assignments?carrier=${encodeURIComponent(account)}`);
      const held = (await r.json()) as Assignment[];
      const approved = await this.all<RightsRequest>("requests", { agent: a.agent, state: "approved" });
      const from = new Map(approved.map((x) => [x.assignmentId, x.request]));
      const items = await Promise.all(held.map(async (h) => {
        const item = el("li", {}, `${h.profile} · ${h.room ? await this.roomName(h.room) : "—"} `);
        if (OWN.includes(h.profile)) {
          item.append(this.t("a2a-ui-own-right"));
          return item;
        }
        const request = from.get(h.id);
        const end = () => request
          ? this.op("revokeRights", { request })
          : this.api(`/v1/assignments/${encodeURIComponent(h.id)}`, { method: "DELETE" });
        item.append(this.button("a2a-ui-revoke", () => this.act(end, () => this.rights(a, account, into))));
        return item;
      }));
      into.replaceChildren(items.length > 0 ? el("ul", {}, ...items) : el("p", {}, this.t("a2a-ui-no-rights")));
    } catch (e) {
      this.fail(e);
    }
  }
}

customElements.define("a2a-accounts", Accounts);
