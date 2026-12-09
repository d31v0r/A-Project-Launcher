import { defineConfig } from "vitest/config";

export default defineConfig({
  test: {
    environment: "node",
    include: ["ui/**/*.test.js"],
    environmentMatchGlobs: [["ui/user-flows.test.js", "jsdom"]]
  }
});
