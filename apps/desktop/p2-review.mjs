// Offline Web baseline: Vite in memory, isolated Edge context, no listener or native IPC.
import { build } from "vite";
import { createRequire } from "node:module";
import { mkdir, writeFile, readFile } from "node:fs/promises";
import { resolve, extname } from "node:path";
import assert from "node:assert/strict";
const { chromium } = createRequire(import.meta.url)(process.env.UNVET_PLAYWRIGHT || "playwright");
const stage = process.argv[2];
assert(["before", "after", "cockpit", "adjust"].includes(stage));
const adjust = stage === "adjust";
const replay = stage === "cockpit" || adjust;
const dir = replay ? resolve(process.env.UNVET_REPLAY_DIR ?? "../../target/review/output/p23", adjust ? "adjust" : ".") : resolve("../../target/review/output/p2", stage);
await mkdir(dir, { recursive: true });
// Only the in-memory dev IPC provider changes. Leave the product UI and poll interval intact.
const probe = {
	name: "unvet-trace",
	enforce: "pre",
	transform(src, id) {
		if (!id.endsWith("/dev-ipc-mock.ts")) return;
		assert(src.includes("...runtimeSnapshot,"));
		return src
			.replace("...runtimeSnapshot,", "...runtimeSnapshot, ...(window.__sample ?? {}),")
			.replace('case "get_runtime_snapshot":', 'case "get_runtime_snapshot": window.__observed=window.__index;');
	},
};
const bundle = await build({ plugins: replay ? [probe] : [], build: { write: false }, logLevel: "error" });
const assets = new Map(bundle.output.map((f) => ["/" + f.fileName, f.code ?? f.source]));
assets.set("/unvet-icon.png", await readFile("public/unvet-icon.png"));
const browser = await chromium.launch({ channel: "msedge", headless: true });
try {
	const results = { edge: browser.version(), runs: [] };
	for (let n = 0; n < (replay ? 1 : 3); n++) {
		const page = await browser.newPage({ viewport: { width: 1440, height: 960 }, locale: "ja-JP", colorScheme: "dark" });
		page.setDefaultTimeout(4500);
		const errors = [];
		const settle = async () => {
			await page.mouse.move(2, 2);
			await page.waitForTimeout(550);
			await paint();
		};
		page.on("pageerror", (e) => errors.push(e.message));
		await page.route("**/*", (r) => {
			const url = new URL(r.request().url()),
				path = url.pathname === "/" ? "/index.html" : url.pathname;
			if (url.hostname !== "review.invalid" || !assets.has(path)) return r.abort();
			const body = assets.get(path);
			return r.fulfill({
				body: typeof body === "string" ? body : Buffer.from(body),
				contentType: {
					".html": "text/html",
					".css": "text/css",
					".js": "application/javascript",
					".png": "image/png",
					".svg": "image/svg+xml",
					".woff2": "font/woff2",
				}[extname(path)],
			});
		});
		await page.clock.setFixedTime(new Date("2026-12-18T03:00:00Z"));
		await page.goto("https://review.invalid/");
		const nav = page.locator(".side-rail button");
		await nav.first().waitFor();
		assert.equal(await nav.count(), 5);
		const paint = () =>
			page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(() => done(performance.now())))));
		const ready = await paint(),
			actions = [];
		assert.ok(await page.locator("img.brand-mark").evaluate((el) => el.naturalWidth > 0));
		for (const [i, name] of ["pose", "runtime", "filter", "blend", "settings"].entries()) {
			const t = await page.evaluate(() => performance.now());
			await nav.nth(i).focus();
			await page.keyboard.press("Enter");
			await page.locator(".side-rail button.active").nth(0).waitFor();
			assert.equal(await nav.nth(i).getAttribute("aria-current"), "page");
			actions.push(Math.round((await paint()) - t));
			if (n === 0 && !replay) {
				await settle();
				await page.screenshot({ path: dir + "/" + name + ".png", animations: "disabled" });
				await writeFile(dir + "/" + name + ".txt", await page.locator("body").innerText());
			}
		}
		const dom = await page.locator("*").count();
		await nav.nth(3).click();
		await page.getByRole("button", { name: "ドライビング", exact: true }).click();
		const range = page.locator('input[type=range][min="50"][max="200"]');
		await range.waitFor();
		assert.equal(await range.inputValue(), "100");
		await range.press("ArrowRight");
		await page.waitForTimeout(300);
		assert.equal(await range.inputValue(), "101");
		if (n === 0 && !replay) {
			await settle();
			assert.equal(await range.inputValue(), "101");
			await page.screenshot({ path: dir + "/driving.png", animations: "disabled" });
		}
		if (replay) {
			await range.press("ArrowLeft");
			await page.waitForTimeout(300);
			assert.equal(await range.inputValue(), "100");
			await page.mouse.move(1, 1);
			const trace = JSON.parse(await readFile(dir + "/trace.json", "utf8"));
			assert.equal(trace.length, adjust ? 72 : 144);
			for (const [i, state] of trace.entries()) {
				if (adjust && i === 36) {
					for (let j = 0; j < 10; j++) await range.press("ArrowRight");
					assert.equal(await range.inputValue(), "110");
				}
				assert.equal(+(await range.inputValue()), Math.round(state.blend.driving.sensitivity * 100));
				await page.evaluate(
					([index, s]) => {
						window.__sample = s;
						window.__index = index;
					},
					[i, state]
				);
				await page.waitForFunction((index) => window.__observed === index, i);
				await paint();
				const meter = page.locator(".scope");
				await meter.waitFor();
				const values = await meter.locator("output").allTextContents();
				assert.equal(values.length, 6);
				const expected = [
					...state.blendReading.head,
					...state.blendReading.eye,
					state.lookYawNorm * 100,
					state.lookPitchNorm * 100,
				];
				for (let j = 0; j < 6; j++)
					assert.ok(Math.abs(parseFloat(values[j]) - expected[j]) < 0.051, JSON.stringify([i, j, values, expected]));
				if ([0, 16, 56, 76, 118, 143].includes(i)) console.log(i, values, await meter.boundingBox());
				await page.screenshot({ path: dir + "/w" + String(i).padStart(3, "0") + ".png", animations: "disabled" });
			}
			await page.evaluate(() => {
				window.__sample = null;
			});
		}
		await page.getByRole("button", { name: "通常の合成", exact: true }).click();
		await page.getByRole("button", { name: "首のみ", exact: true }).click();
		await page.waitForTimeout(300);
		assert.equal(await page.getByRole("button", { name: "首のみ", exact: true }).getAttribute("aria-pressed"), "true");
		assert.deepEqual(errors, []);
		results.runs.push({ ready: Math.round(ready), actions, dom });
		await page.close();
	}
	console.log(results);
	await writeFile(dir + "/web.json", JSON.stringify(results, null, 2));
} finally {
	await browser.close();
}
