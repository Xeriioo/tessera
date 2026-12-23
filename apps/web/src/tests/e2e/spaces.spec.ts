import { expect, test } from "@playwright/test";

// A share its owner keeps, and one its visitors add to.

const text = (name: string, content: string) => ({
  buffer: Buffer.from(content),
  mimeType: "text/plain",
  name,
});

test.describe("spaces and albums", { tag: "@authenticated" }, () => {
  test("the owner replaces and removes files behind the same link", async ({
    page,
  }) => {
    const stamp = Date.now();
    const created = await page.request.post(
      `/api/v1/shares?filename=plan-${stamp}.txt`,
      { data: Buffer.from("first") }
    );
    expect(created.ok(), await created.text()).toBe(true);
    const { code } = (await created.json()) as { code: string };

    // Turned into a space where any share's settings are
    await page.goto("/shares");
    const row = page.getByRole("row").filter({ hasText: `plan-${stamp}` });
    await row.getByRole("button", { name: `Manage ${code}` }).click();
    const settings = page.getByRole("dialog");
    await settings.getByRole("switch", { name: "Permanent space" }).click();
    await expect(settings.getByLabel("Expires in")).toHaveCount(0);
    await settings.getByRole("button", { name: "Done" }).click();
    await page.getByRole("tab", { name: "Spaces" }).click();
    await expect(page).toHaveURL(/only=spaces/u);
    await expect(row).toBeVisible();

    await page.goto(`/s/${code}`);
    const picker = page.locator('input[type="file"]');
    await picker.first().setInputFiles(text("budget.txt", "second"));
    const list = page.getByRole("list", { name: "2 files" });
    await expect(list.getByText("budget.txt")).toBeVisible();

    await page.getByRole("button", { name: "Edit files" }).click();
    const choosing = page.waitForEvent("filechooser");
    await page.getByRole("button", { name: "Replace budget.txt" }).click();
    const chooser = await choosing;
    await chooser.setFiles(text("budget-v2.txt", "third"));
    await expect(page.getByText("budget-v2.txt").first()).toBeVisible();
    await page
      .getByRole("button", { name: `Remove plan-${stamp}.txt` })
      .click();
    await page.getByRole("button", { exact: true, name: "Remove" }).click();
    await expect(page.getByText(`plan-${stamp}.txt`)).toHaveCount(0);

    const served = await page.request.get(`/s/${code}/download`);
    expect(await served.text()).toBe("third");
    await page.request.delete(`/api/v1/shares/${code}`);
  });

  test("a visitor adds a file under their name, and nothing more", async ({
    browser,
    page,
  }) => {
    const created = await page.request.post(
      "/api/v1/shares?filename=welcome.txt",
      { data: Buffer.from("hello") }
    );
    const { code } = (await created.json()) as { code: string };
    const opened = await page.request.patch(`/api/v1/shares/${code}`, {
      data: { contributions: true },
    });
    expect(opened.ok(), await opened.text()).toBe(true);

    const other = await browser.newContext({
      storageState: { cookies: [], origins: [] },
    });
    const visitor = await other.newPage();
    await visitor.goto(`/s/${code}`);
    await visitor.locator("#sender-name").fill("Camille");
    await visitor
      .locator('input[type="file"]')
      .first()
      .setInputFiles(text("lake.txt", "water"));
    const added = visitor.getByRole("listitem").filter({ hasText: "lake.txt" });
    await expect(added.getByText("Camille")).toBeVisible();
    await expect(visitor.getByText("Edit files")).toHaveCount(0);

    // One of two does not get through: trying again sends that one alone
    await visitor.route(/filename=boat/u, (route) => route.abort(), {
      times: 1,
    });
    await visitor
      .locator('input[type="file"]')
      .first()
      .setInputFiles([text("shore.txt", "sand"), text("boat.txt", "wood")]);
    await visitor.getByRole("button", { name: "Try again" }).click();
    await expect(
      visitor.getByRole("list", { name: "4 files" }).getByText("boat.txt")
    ).toBeVisible();
    await other.close();

    await page.goto(`/s/${code}`);
    await expect(page.getByText("Camille")).toHaveCount(3);
    await page.request.delete(`/api/v1/shares/${code}`);
  });
});
