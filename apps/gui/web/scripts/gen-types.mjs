// 由 src/core/schemas.json（Rust 侧 apps/gui/src-tauri/src/schema.rs 生成）生成 src/core/types.gen.ts。
// ADR-008：前端不手写 DTO 类型。DTO 改动后：先在仓库根目录运行
//   BILI23_UPDATE_SCHEMAS=1 cargo test -p bili23-gui schema
// 再运行 pnpm gen:types。
import { readFile, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { compile } from "json-schema-to-typescript";

const here = (p) => fileURLToPath(new URL(p, import.meta.url));
const schema = JSON.parse(await readFile(here("../src/core/schemas.json"), "utf8"));

const ts = await compile(schema, "CoreTypes", {
  bannerComment:
    "/* 由 scripts/gen-types.mjs 从 src/core/schemas.json 生成，请勿手改（ADR-008）。 */",
  additionalProperties: false,
  declareExternallyReferenced: true,
  unreachableDefinitions: true,
  strictIndexSignatures: true,
  format: false,
  style: { singleQuote: false },
});

await writeFile(here("../src/core/types.gen.ts"), ts.replace(/\r\n/g, "\n"), "utf8");
console.log("已生成 src/core/types.gen.ts");
