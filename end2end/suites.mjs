import { randomBytes } from "node:crypto";
import { join } from "node:path";

// Loads a page and waits until the browser code has taken over.
export const go = async (page, path) => {
  const reply = await page.goto(path);
  await page.waitForLoadState("networkidle");
  return reply;
};
const text = (page) => page.locator("body").innerText();
const sees = (page, value) => page.getByText(value).first().waitFor().then(() => true, () => false);

const PAGES = [
  "/", "/user", "/user/find/prov-xinyi", "/user/bookings", "/user/bookings/UB-DEMO01", "/user/bookings/UB-DEMO02",
  "/user/bookings/UB-DEMO03", "/user/bookings/UB-DEMO04", "/user/consult", "/user/safety", "/user/setup",
  "/user/report?booking=UB-DEMO01", "/provider", "/provider/offer", "/provider/setup", "/provider/bookings/UB-DEMO12",
  "/provider/bookings/UB-DEMO14", "/admin", "/admin/verifications", "/admin/providers", "/admin/bookings",
  "/admin/reports", "/signin", "/nothing-here",
];
async function sweep({ open, check }, options, label) {
  const page = await open(options);
  for (const path of PAGES) {
    const reply = await go(page, path);
    check(`${label} ${path}`, reply.status() === (path === "/nothing-here" ? 404 : 200), `status ${reply.status()}`);
    const wide = await page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);
    if (wide > 0) check(`${label} ${path} fits the screen`, false, `${wide}px too wide`);
  }
}

export const suites = {
  desktop: (t) => sweep(t, {}, "desktop"),
  phone: (t) => sweep(t, { viewport: { width: 375, height: 800 }, hasTouch: true, isMobile: true }, "phone"),
  dark: (t) => sweep(t, { colorScheme: "dark" }, "dark"),

  async welcome({ open, check, shots }) {
    const state = (page, name) => page.locator(`.bridge[data-state=${name}]`).waitFor({ timeout: 40_000 }).then(() => true, () => false);
    // Counts amber bridge pixels in the gap between the letters, on a copy of what is on screen.
    const amber = async (page) => {
      const png = (await page.locator(".bridge canvas").screenshot()).toString("base64");
      return page.evaluate(async (png) => {
        const image = new Image();
        image.src = `data:image/png;base64,${png}`;
        await image.decode();
        const c = document.createElement("canvas");
        [c.width, c.height] = [image.width, image.height];
        const g = c.getContext("2d");
        g.drawImage(image, 0, 0);
        const d = g.getImageData(0, 0, c.width, c.height).data;
        let n = 0;
        for (let i = 0; i < d.length; i += 4) if (d[i] > 200 && d[i + 1] > 110 && d[i + 1] < 200 && d[i + 2] < 90) n++;
        return n;
      }, png);
    };
    const page = await open();
    await page.goto("/");
    check("the bridge starts broken", await state(page, "broken"));
    await page.screenshot({ path: join(shots, "welcome-1-broken.png") });
    check("the pieces start to join", await state(page, "joining"));
    await page.waitForTimeout(700);
    await page.screenshot({ path: join(shots, "welcome-2-joining.png") });
    check("the bridge connects", await state(page, "connected"));
    const again = page.getByRole("button", { name: "Build the bridge again" });
    check("it can be built again", await again.isEnabled());
    await page.waitForTimeout(6000);
    await page.screenshot({ path: join(shots, "welcome-3-connected.png") });
    check("the 3D bridge is really drawn", (await amber(page)) > 1500, `${await amber(page)} amber pixels`);
    await again.click();
    check("building it again starts from broken", await state(page, "broken") && await state(page, "connected"));
    await page.getByRole("link", { name: "I'm a new student" }).click();
    check("leaving the page works", await sees(page, "8 ambassadors"));
    await page.goBack();
    check("coming back plays it again", await state(page, "connected"));

    for (const [name, options] of [["dark", { colorScheme: "dark" }], ["laptop", { viewport: { width: 1366, height: 680 } }],
      ["phone", { viewport: { width: 375, height: 800 }, isMobile: true, hasTouch: true }]]) {
      const calm = await open({ reducedMotion: "reduce", ...options });
      await calm.goto("/");
      const started = Date.now();
      check(`${name}, reduced motion: already connected`, await state(calm, "connected") && Date.now() - started < 3500);
      await calm.waitForTimeout(500);
      await calm.screenshot({ path: join(shots, `welcome-${name}.png`) });
    }
    const flat = await open();
    await flat.addInitScript(() => (HTMLCanvasElement.prototype.getContext = () => null));
    await flat.goto("/");
    check("without WebGL a drawn bridge is shown", await state(flat, "flat") && await flat.locator(".bridge-drawn").isVisible());
    await flat.waitForTimeout(3600);
    await flat.screenshot({ path: join(shots, "welcome-flat.png") });
  },

  async booking({ open, check }) {
    const student = await open();
    await go(student, "/user");
    // Moving around happens without a full page load.
    await student.evaluate(() => (window.stayed = true));
    check("study level has two choices", (await student.getByLabel("Study level").locator("option").allInnerTexts()).join() === "Any,Undergraduate,Postgraduate");
    await student.getByLabel("Study level").selectOption("postgraduate");
    await student.getByRole("button", { name: "Apply filters" }).click();
    check("filtering updates the list", await sees(student, "3 ambassadors"));
    check("filters are in the address", student.url().includes("level=postgraduate"));
    await student.getByRole("link", { name: "Clear" }).click();
    check("clearing filters restores the list", await sees(student, "8 ambassadors"));
    await student.getByRole("link", { name: /Wang Xinyi/ }).click();
    await student.getByRole("heading", { name: "Request a session" }).waitFor();
    check("navigation keeps the page alive", await student.evaluate(() => window.stayed === true));

    await student.locator("label", { hasText: /^2 hours$/ }).click();
    check("the total follows the length", (await student.locator("#total").innerText()) === "£36");
    const days = student.locator("fieldset", { hasText: "Day" }).locator("label");
    await days.nth(1).click();
    const day = await days.nth(1).innerText();
    check("the chosen day is selected", await days.nth(1).locator("input").isChecked());
    const send = student.getByRole("button", { name: "Send request" });
    await send.click();
    check("a start time is required", student.url().includes("/user/find/")
      && await student.evaluate(() => document.activeElement.name === "slot"));
    const times = student.locator("fieldset", { hasText: "Start time" }).locator("label");
    const time = await times.nth(0).innerText();
    await times.nth(0).click();
    await student.getByLabel("Meeting point").selectOption("library");
    await student.getByLabel("Message to the ambassador").fill("Meet me by the <door>");
    await send.click();
    await student.waitForURL(/\/user\/bookings\/UB-/);
    const id = student.url().split("/").pop();
    check("the request opens its booking", await sees(student, "Waiting for Wang Xinyi"));
    const body = await text(student);
    check("day, time, length and note are kept",
      body.includes(`${day}, ${time} · 2 hours`) && body.includes("Meet me by the <door>"), body.slice(0, 600));

    const guide = await open();
    await go(guide, "/provider");
    const card = guide.locator("li", { hasText: "Meet me by the <door>" });
    check("the ambassador sees the request with a verified mark", await card.getByRole("img", { name: "Verified" }).isVisible());
    await card.getByRole("button", { name: "Accept" }).click();
    check("accepting moves it to upcoming", await guide.locator(`a[href$="${id}"]`, { hasText: "payment due" }).waitFor().then(() => true, () => false));

    await student.reload();
    await student.waitForLoadState("networkidle");
    await student.getByRole("button", { name: "Pay £36 (demo)" }).click();
    check("paying confirms the session", await sees(student, "Your session is confirmed"));
    await go(guide, `/provider/bookings/${id}`);
    await guide.getByRole("button", { name: "Mark session as done" }).click();
    check("completing it starts a payout", await sees(guide, "Payout pending"));
    check("the split is 75/25", (await text(guide)).includes("£27") && (await text(guide)).includes("−£9"));

    await student.reload();
    await student.waitForLoadState("networkidle");
    await student.locator("label:has(input[name=rating][value='4'])").click();
    await student.getByLabel("What went well").fill("Friendly and on time");
    await student.getByRole("button", { name: "Post review" }).click();
    check("the review is shown", await sees(student, "Your review") && await student.getByRole("img", { name: "4/5" }).isVisible());
    await go(student, "/user/find/prov-xinyi");
    check("the review is public", await sees(student, "Friendly and on time"));

    await go(student, "/user/bookings/UB-DEMO02");
    await student.locator("summary", { hasText: "Cancel booking" }).click();
    await student.getByRole("button", { name: "Yes, cancel it" }).click();
    check("a paid booking can be cancelled", await sees(student, "This booking was cancelled"));

    const admin = await open();
    await go(admin, "/admin/bookings");
    const row = admin.locator("tr", { hasText: id });
    await row.getByRole("button", { name: "Mark paid out" }).click();
    await row.getByText("Paid out", { exact: true }).waitFor();
    check("the admin records the payout", true);
    await admin.locator("tr", { hasText: "UB-DEMO02" }).getByRole("button", { name: "Mark refunded" }).click();
    check("the admin records the refund", await admin.locator("tr", { hasText: "UB-DEMO02" }).getByText("Refunded").waitFor().then(() => true, () => false));
  },

  async accounts({ open, check }) {
    // Generated here, never printed.
    const email = `e2e.${randomBytes(4).toString("hex")}@durham.ac.uk`;
    const password = randomBytes(12).toString("base64url");
    const page = await open();
    await go(page, "/signin");
    await page.getByRole("tab", { name: "Create account" }).click();
    const form = page.locator("form", { has: page.locator("[name=consent]") });
    await form.getByLabel("Full name").fill("Gao Ming");
    await form.getByLabel("University email").fill("gao@gmail.com");
    await form.locator("[name=password]").fill(password);
    await form.getByRole("button", { name: "Show" }).click();
    check("the password can be shown", (await form.locator("[name=password]").getAttribute("type")) === "text");
    await form.locator("[name=consent]").check();
    await form.getByRole("button", { name: "Create account" }).click();
    check("other email domains are refused", await sees(page, "Use your university email at durham.ac.uk"));
    check("a failed attempt keeps what was typed", (await form.getByLabel("Full name").inputValue()) === "Gao Ming");
    await form.getByLabel("University email").fill(email);
    await form.getByRole("button", { name: "Create account" }).click();
    await page.waitForURL("**/user/setup");
    check("registering signs in and opens setup", await sees(page, "Signed in as") && !(await text(page)).includes("Viewing as"));
    check("the sign-in email is locked", !(await page.getByLabel("University email").isEditable()));
    check("no verified mark yet", (await page.getByRole("img", { name: "Verified" }).count()) === 0);
    await page.locator("[name=id_card]").check();
    await page.getByRole("button", { name: "Submit for verification" }).click();
    check("submitting puts the account in review", await sees(page, "In review"));

    const admin = await open();
    await go(admin, "/admin/verifications");
    const item = () => admin.locator("li", { hasText: email });
    await item().getByLabel("Reason shown to the person").fill("Name does not match");
    await item().getByRole("button", { name: "Reject" }).click();
    await admin.locator("tr", { hasText: email }).waitFor();
    await go(page, "/user/setup");
    check("a rejected student sees why", await sees(page, /Name does not match/));
    await page.locator("[name=id_card]").check();
    await page.getByRole("button", { name: "Submit for verification" }).click();
    await sees(page, "In review");
    await admin.reload();
    await admin.waitForLoadState("networkidle");
    await item().getByRole("button", { name: "Approve account" }).click();
    await admin.locator("tr", { hasText: email }).getByText("Verified").waitFor();
    await go(page, "/user/find/prov-xinyi");
    check("approval adds the verified mark", (await page.locator("header, div.border-b").getByRole("img", { name: "Verified" }).count()) > 0);
    check("a verified student can book", await page.getByRole("button", { name: "Send request" }).isVisible());

    const reply = await go(page, "/provider");
    check("a student cannot open the ambassador side", reply.status() === 403 && await sees(page, /Sign out to switch roles/));
    await go(page, "/signin");
    check("/signin recognises the visitor", await sees(page, "You're signed in as Gao Ming"));
    await page.getByRole("button", { name: "Sign out" }).first().click();
    await page.waitForURL((u) => u.pathname === "/");
    await go(page, "/user/bookings");
    check("signing out returns to the demo accounts", await sees(page, "Viewing as"));

    await go(page, "/signin");
    const signIn = page.locator("form", { has: page.locator("#signin-email") });
    await signIn.locator("#signin-email").fill(email);
    await signIn.locator("[name=password]").fill("not the password");
    await signIn.getByRole("button", { name: "Sign in" }).click();
    check("a wrong password is explained", await sees(page, "Incorrect email or password."));
    await signIn.locator("[name=password]").fill(password);
    await signIn.getByRole("button", { name: "Sign in" }).click();
    await page.waitForURL("**/user");
    check("signing in shows who you are", await sees(page, "Signed in as") && await sees(page, "Gao Ming"));
  },

  async ambassador({ open, check }) {
    const page = await open();
    await go(page, "/provider");
    await page.locator("select").first().selectOption("prov-new");
    check("the demo menu switches ambassador", await sees(page, "Set up your ambassador profile"));
    await page.getByRole("link", { name: "Start setup" }).click();
    await page.getByLabel("I am a", { exact: true }).selectOption("phd");
    await page.getByLabel("Course and year").fill("PhD History");
    await page.getByLabel("Headline (English)").fill("Quiet help on Sundays");
    await page.getByLabel("About you (English)").fill("I know every archive, bus route and bakery in Durham.");
    await page.getByLabel("Rate per hour").fill("20");
    await page.locator("label", { hasText: "Transport and getting around" }).click();
    await page.locator("label", { hasText: "Mandarin" }).click();
    await page.locator("li", { hasText: "Sunday" }).locator("input").check();
    await page.locator("[name='start[6]']").selectOption("12");
    await page.locator("[name='end[6]']").selectOption("11");
    await page.locator("[name=id_card]").check();
    await page.locator("[name=conduct]").check();
    const submit = page.getByRole("button", { name: "Submit for approval" });
    await submit.click();
    check("impossible hours are refused", await sees(page, "Use a valid interval between 08:00 and 20:00."));
    check("a refused form keeps its text", (await page.getByLabel("Course and year").inputValue()) === "PhD History");
    await page.locator("[name='end[6]']").selectOption("16");
    await submit.click();
    check("a complete application is accepted", await sees(page, "Submitted. An admin will review your application."));
    check("the form becomes an editor", await page.getByRole("button", { name: "Save profile" }).isVisible());
    check("the chosen day and hours are kept", (await page.locator("[name='start[6]']").inputValue()) === "12"
      && await page.locator("li", { hasText: "Sunday" }).locator("input").isChecked());

    const admin = await open();
    await go(admin, "/admin/providers");
    const card = () => admin.locator("li", { hasText: "Quiet help on Sundays" });
    check("listing waits for account verification", await card().getByText("Verify this person's account").isVisible());
    await go(admin, "/admin/verifications");
    await admin.locator("li", { hasText: "new.provider@" }).getByRole("button", { name: "Approve account" }).click();
    await admin.locator("tr", { hasText: "new.provider@" }).waitFor();
    await go(admin, "/admin/providers");
    await card().getByRole("button", { name: "Approve and list" }).click();
    check("university approval must be ticked", await card().isVisible());
    await card().getByLabel("The university has approved this person").check();
    await card().getByRole("button", { name: "Approve and list" }).click();
    await admin.locator("tr", { hasText: "PhD History" }).getByText("Listed").waitFor();

    const student = await open();
    await go(student, "/user?degree=history");
    check("the new ambassador can be found", await sees(student, "Quiet help on Sundays") && await sees(student, "1 ambassador"));

    await go(student, "/user/report?booking=UB-DEMO01");
    await student.getByLabel("What happened?").selectOption("misconduct");
    await student.getByLabel("Tell us what happened").fill("They asked me to pay extra in cash afterwards.");
    await student.getByRole("button", { name: "Send report" }).click();
    await student.getByText("Report received").waitFor();
    const id = (await text(student)).match(/RP-[A-Z0-9]+/)?.[0];
    check("a report returns its reference", Boolean(id));
    await go(admin, "/admin/reports");
    const report = () => admin.locator("li", { hasText: id });
    await report().getByLabel("Status").selectOption("reviewing");
    await report().getByLabel("Admin note").fill("Asked both sides");
    await report().getByRole("button", { name: "Save" }).click();
    await report().getByText("Reviewing", { exact: true }).locator("visible=true").first().waitFor();
    await report().getByRole("button", { name: "Suspend Wang Xinyi" }).click();
    check("suspending from a report works", await report().getByText("is currently suspended").waitFor().then(() => true, () => false));
    check("the admin note is kept", (await report().getByLabel("Admin note").inputValue()).trim() === "Asked both sides");
    await go(student, "/user/find/prov-xinyi");
    check("a suspended ambassador cannot be booked", await sees(student, "not taking bookings right now"));
    await go(admin, "/admin/providers");
    await admin.locator("tr", { hasText: "Wang Xinyi" }).getByRole("button", { name: "Reinstate" }).click();
    await admin.locator("tr", { hasText: "Wang Xinyi" }).getByText("Listed").waitFor();

    await go(admin, "/admin");
    await admin.locator("summary", { hasText: "Reset demo data" }).click();
    await admin.locator("[name=confirm]").check();
    await admin.getByRole("button", { name: "Reset demo data" }).click();
    await admin.waitForLoadState("networkidle");
    await go(student, "/user?degree=history");
    check("reset restores the original demo", await sees(student, "No ambassadors match those filters"));
  },

  async offer({ open, check }) {
    const guide = await open();
    await go(guide, "/provider");
    const posted = guide.locator("section", { hasText: "What students can book" });
    check("the dashboard shows what is posted", (await posted.innerText()).includes("Bank account setup") && (await posted.innerText()).includes("Saturday"));
    await guide.getByRole("link", { name: "Edit services and times" }).click();
    await guide.getByRole("heading", { name: "Services and times" }).waitFor();
    const chip = (name) => guide.locator("label", { hasText: name });
    const day = (name) => guide.locator("li", { hasText: name });
    await chip("GP registration").click();
    await chip("Bank account setup").click();
    await day("Sunday").locator("input").check();
    await guide.locator("[name='start[6]']").selectOption("15");
    await guide.locator("[name='end[6]']").selectOption("9");
    const post = guide.getByRole("button", { name: "Post services and times" });
    await post.click();
    check("impossible hours are refused", await sees(guide, "Use a valid interval between 08:00 and 20:00."));
    await guide.locator("[name='end[6]']").selectOption("18");
    await day("Monday").locator("input").uncheck();
    await post.click();
    check("new services and times are posted", await sees(guide, "Posted. Students can book these times now."));
    check("the form keeps them", await day("Sunday").locator("input").isChecked()
      && !(await day("Monday").locator("input").isChecked()) && await chip("GP registration").locator("input").isChecked());

    const student = await open();
    await go(student, "/user/find/prov-xinyi");
    const body = await text(student);
    check("students see the new times", body.includes("15:00–18:00") && !/Monday\s+10:00/.test(body));
    const services = (await student.locator("#service option").allInnerTexts()).join();
    check("students can book the new service only", services.includes("GP registration") && !services.includes("Bank account setup"), services);
    const days = await student.locator("fieldset", { hasText: "Day" }).locator("label").allInnerTexts();
    check("Sundays are bookable and Mondays are not", days.some((d) => d.includes("Sun")) && !days.some((d) => d.includes("Mon")), days.join());
    await go(student, "/user?service=healthcare");
    check("the service filter finds them", await sees(student, /Wang Xinyi/));

    await go(guide, "/provider");
    check("the dashboard follows", (await posted.innerText()).includes("GP registration") && (await posted.innerText()).includes("15:00–18:00"));
    await guide.locator("select").first().selectOption("prov-new");
    await sees(guide, "Set up your ambassador profile");
    await go(guide, "/provider/offer");
    check("a new ambassador is sent to setup first", await guide.getByRole("link", { name: "Start setup" }).isVisible());
  },

  async consultation({ open, check, shots }) {
    const page = await open();
    await go(page, "/user/consult");
    await page.getByRole("button", { name: /Chinese police/ }).click();
    check("a suggested question is answered", await sees(page, /Hang up or stop replying/));
    check("offline answers say where they come from", await sees(page, "From the safety guide"));
    const box = page.locator("textarea");
    await box.fill("What should I bring to open a bank account?");
    await box.press("Enter");
    check("Enter sends a question", await sees(page, /Each bank sets its own requirements/));
    check("the conversation stays on screen", (await text(page)).includes("Hang up or stop replying"));

    await page.getByRole("button", { name: "Switch to Chinese" }).click();
    check("the language switches without losing the chat", await sees(page, "免费防诈骗与到校咨询") && (await text(page)).includes("Hang up"));
    check("the page is marked as Chinese", (await page.locator("html").getAttribute("lang")) === "zh-Hans");
    await box.fill("我已经转账了，怎么办？");
    await page.getByRole("button", { name: "发送" }).click();
    const before = await page.evaluate(() => scrollY);
    check("Chinese questions get Chinese answers", await sees(page, /拨打 159/));
    const view = await page.evaluate(() => {
      const chat = document.querySelector("#chat");
      return { page: scrollY, header: document.querySelector("header").getBoundingClientRect().top, left: chat.scrollHeight - chat.scrollTop - chat.clientHeight };
    });
    check("the newest answer is in view and the page stays put", view.left < 5 && view.header >= 0 && view.page === before, JSON.stringify(view));
    await page.screenshot({ path: join(shots, "consult-zh.png") });
    await page.getByRole("link", { name: "找大使" }).click();
    check("the language carries to other pages", await sees(page, "8 位大使"));
    await page.getByRole("button", { name: "切换到英文" }).click();
    check("and back to English", await sees(page, "8 ambassadors"));
  },

  async pictures({ open, check, shots }) {
    const desktop = await open();
    const phone = await open({ viewport: { width: 375, height: 800 }, isMobile: true, hasTouch: true });
    const dark = await open({ colorScheme: "dark" });
    // The welcome page is taken with its bridge already built.
    const calm = { reducedMotion: "reduce" };
    const desktopHome = await open(calm);
    const phoneHome = await open({ ...calm, viewport: { width: 375, height: 800 }, isMobile: true, hasTouch: true });
    const darkHome = await open({ ...calm, colorScheme: "dark" });
    const shoot = async (page, path, name) => {
      await go(page, path);
      await page.screenshot({ path: join(shots, `${name}.png`), fullPage: true });
    };
    await Promise.all([
      (async () => {
        for (const [path, name] of [["/user", "directory"], ["/user/find/prov-xinyi", "profile"],
          ["/provider", "provider"], ["/provider/setup", "provider-setup"], ["/provider/offer", "provider-offer"], ["/admin/providers", "admin-ambassadors"],
          ["/signin?mode=register", "register"]]) await shoot(desktop, path, name);
      })(),
      ...[[desktopHome, "landing"], [phoneHome, "phone-landing"], [darkHome, "dark-landing"]].map(([p, name]) => shoot(p, "/", name)),
      shoot(phone, "/user/find/prov-xinyi", "phone-profile"),
      shoot(dark, "/user/bookings/UB-DEMO03", "dark-booking"),
    ]);
    check("screenshots taken", true);
  },
};
