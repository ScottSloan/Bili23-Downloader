/**
 * 检查译文：源码里 tr`…` 用到的键在每份译文里都有且占位符一致；译文里没有用不到的键；源码里没有漏翻的中文
 * （注释、console 输出与正则除外；确实不用翻译的一行末尾写 `i18n-ignore`）。`--list` 只输出全部键。
 */
import { readFileSync, readdirSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const src = join(root, "src");
const HAN = /\p{Script=Han}/u;
const files = readdirSync(src, { recursive: true, encoding: "utf8" })
  .filter((f) => /\.tsx?$/.test(f) && !/types\.gen\.ts$/.test(f) && !/^i18n[\\/]/.test(f))
  .map((f) => join(src, f));

const keys = new Set();
const problems = [];

/** 扫描一个文件：跳过注释，收集 tr 模板的键，报告其余字符串与 JSX 文字里的中文 */
function scan(file) {
  const s = readFileSync(file, "utf8");
  const lines = s.split("\n");
  const lineOf = (i) => s.slice(0, i).split("\n").length;
  const report = (i, text) => {
    const line = lines[lineOf(i) - 1];
    if (!/i18n-ignore|console\./.test(line)) problems.push(`${relative(root, file)}:${lineOf(i)} 没有用 tr：${text.trim().slice(0, 40)}`);
  };
  // 从反引号之后读到配对的反引号，返回 [结束位置, 键]；插值里的内容递归扫描
  const template = (i) => {
    let key = "";
    let n = 0;
    while (i < s.length && s[i] !== "`") {
      if (s[i] === "\\") {
        key += s[i + 1];
        i += 2;
      } else if (s[i] === "$" && s[i + 1] === "{") {
        key += `{${n++}}`;
        i = code(i + 2, true);
      } else key += s[i++];
    }
    return [i + 1, key];
  };
  const code = (i, inner) => {
    let depth = 0;
    let text = "";
    let from = i;
    const flush = () => {
      if (HAN.test(text)) report(from + text.search(HAN), text);
      text = "";
    };
    while (i < s.length) {
      const c = s[i];
      if (c === "/" && s[i + 1] === "/" && s[i - 1] !== ":") {
        i = s.indexOf("\n", i);
        if (i < 0) i = s.length;
      } else if (c === "/" && s[i + 1] === "*") i = s.indexOf("*/", i) + 2;
      else if (c === "/" && /[(,=:]\s*$/.test(s.slice(Math.max(0, i - 4), i)) && /^\/(?![*/])(?:\\.|\[(?:\\.|[^\]\n])*\]|[^/\\\n])+\/[a-z]*/.test(s.slice(i, i + 300))) {
        i += s.slice(i, i + 300).match(/^\/(?:\\.|\[(?:\\.|[^\]\n])*\]|[^/\\\n])+\/[a-z]*/)[0].length;
      } else if (c === '"' || (c === "'" && /[\s([{,=:?|&]/.test(s[i - 1]))) {
        let j = i + 1;
        while (j < s.length && s[j] !== c && s[j] !== "\n") j += s[j] === "\\" ? 2 : 1;
        if (HAN.test(s.slice(i, j))) report(i, s.slice(i + 1, j));
        i = j + 1;
      } else if (c === "`") {
        const tagged = /(?:^|[^\w$.])tr$/.test(s.slice(Math.max(0, i - 4), i));
        const [end, key] = template(i + 1);
        if (tagged) keys.add(key);
        else if (HAN.test(key)) report(i, key);
        i = end;
      } else {
        if (c === "{") depth++;
        if (c === "}" && depth-- === 0 && inner) return flush(), i + 1;
        if (!text) from = i;
        text += c;
        if (c === "\n") flush();
        i++;
      }
    }
    flush();
    return i;
  };
  code(0, false);
}
files.forEach(scan);

if (process.argv.includes("--list")) {
  console.log(JSON.stringify([...keys], null, 1));
  process.exit();
}
const holes = (t) => [...new Set(t.match(/\{\d+\}/g) ?? [])].sort().join();
for (const lang of ["en-US", "zh-TW"]) {
  const dict = JSON.parse(readFileSync(join(src, "i18n", `${lang}.json`), "utf8"));
  for (const k of keys) {
    if (!dict[k]) problems.push(`${lang} 缺少译文：${k}`);
    else if (holes(k) !== holes(dict[k])) problems.push(`${lang} 占位符不一致：${k}`);
  }
  for (const k of Object.keys(dict)) if (!keys.has(k)) problems.push(`${lang} 多余的译文：${k}`);
}
if (problems.length) {
  console.error(problems.join("\n"));
  console.error(`共 ${problems.length} 个问题`);
  process.exit(1);
}
console.log(`译文齐全：${keys.size} 条`);
