/**
 * 外观选择器：主题风格、强调色、卡片样式。设置页与外观抽屉共用。
 */
import { Tooltip, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { Checkmark16Filled, Eyedropper20Regular } from "@fluentui/react-icons";
import { ACCENT_PRESETS, DIRECTIONS, brandRamp, getDirection, hexToHueSat, onColor, shadowFor, surfacesFor } from "../theme/directions";
import { useUi } from "../store";
import { useEffective } from "../theme/context";
import { tr } from "../i18n";

const useStyles = makeStyles({
  // 三张并排，窄的地方（抽屉）一起变窄，不换行
  row: { display: "grid", gap: "10px", gridTemplateColumns: "repeat(3, minmax(0, 126px))" },
  tile: {
    display: "grid",
    gap: "6px",
    padding: "6px",
    borderRadius: "var(--b23-r-l)",
    border: "1px solid var(--b23-stroke)",
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase200,
    cursor: "pointer",
    textAlign: "center",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  tileOn: { border: "1px solid var(--b23-brand)", boxShadow: "0 0 0 1px var(--b23-brand)", background: "var(--b23-brand-softer)", ":hover": { background: "var(--b23-brand-soft)" } },
  mini: { height: "70px", borderRadius: "6px", overflow: "hidden", position: "relative", display: "grid" },
  swatch: {
    width: "28px",
    height: "28px",
    borderRadius: "50%",
    border: "2px solid transparent",
    cursor: "pointer",
    display: "grid",
    placeItems: "center",
    padding: 0,
    outline: "none",
    ":focus-visible": { boxShadow: `0 0 0 2px ${tokens.colorStrokeFocus2}` },
  },
  swatchOn: { boxShadow: `0 0 0 2px ${tokens.colorNeutralBackground1}, 0 0 0 4px var(--b23-brand)` },
  picker: {
    position: "relative",
    width: "28px",
    height: "28px",
    borderRadius: "50%",
    overflow: "hidden",
    border: `1px dashed ${tokens.colorNeutralStroke1}`,
    display: "grid",
    placeItems: "center",
    // 取色用的 input 是透明的，键盘焦点画在外面这一圈上
    ":has(:focus-visible)": { boxShadow: `0 0 0 2px ${tokens.colorStrokeFocus2}` },
  },
  pickerInput: { position: "absolute", inset: "-8px", opacity: 0, cursor: "pointer" },
});

/** 主题风格：每套一张缩略示意图 */
export function StylePicker() {
  const s = useStyles();
  const direction = useUi((x) => x.direction);
  const setDirection = useUi((x) => x.setDirection);
  const { mode } = useEffective();
  return (
    <div className={s.row}>
      {DIRECTIONS.map((d) => {
        const sf = surfacesFor(d, mode, d.brand.hue);
        const r = brandRamp(d.brand.hue, d.brand.sat);
        const brand = r[mode === "light" ? 80 : 110];
        const expanded = d.nav === "expanded";
        return (
          <Tooltip key={d.id} content={d.tagline} relationship="description">
            <button className={mergeClasses(s.tile, direction === d.id && s.tileOn)} onClick={() => setDirection(d.id)} aria-pressed={direction === d.id}>
              <span className={s.mini} style={{ background: sf.app, gridTemplateColumns: expanded ? "34px 1fr" : "16px 1fr" }}>
                {/* 导航栏示意：展开式是几条"图标 + 文字"，窄栏是几个小方块 */}
                <span style={{ display: "grid", gap: 4, alignContent: "start", padding: "8px 4px" }}>
                  {[0, 1, 2].map((i) =>
                    expanded ? (
                      <span key={i} style={{ height: 5, borderRadius: 3, background: i === 0 ? brand : "rgba(127,127,127,.35)", width: i === 0 ? "100%" : "80%" }} />
                    ) : (
                      <span key={i} style={{ height: 6, width: 6, borderRadius: 2, background: i === 0 ? brand : "rgba(127,127,127,.35)" }} />
                    ),
                  )}
                </span>
                <span style={{ background: sf.canvas, borderTopLeftRadius: 6, padding: 6, display: "grid", gridTemplateColumns: "1fr 1fr", gap: 4, alignContent: "start" }}>
                  {[0, 1, 2, 3].map((i) => (
                    <span key={i} style={{ height: 22, borderRadius: d.radius.s, background: i === 0 ? brand : sf.card, boxShadow: shadowFor(d, mode, d.brand.hue) }} />
                  ))}
                </span>
              </span>
              {d.name}
            </button>
          </Tooltip>
        );
      })}
    </div>
  );
}

interface HueSat {
  hue: number;
  sat: number;
}
const sameColor = (a: HueSat, b: HueSat) => Math.abs(a.hue - b.hue) < 2 && Math.abs(a.sat - b.sat) < 2;

/** 强调色：主题默认 + 预设色板 + 自由取色 */
export function AccentPicker() {
  const s = useStyles();
  const accent = useUi((x) => x.accent);
  const setAccent = useUi((x) => x.setAccent);
  const dir = getDirection(useUi((x) => x.direction));
  const { mode } = useEffective();
  const current = accent ? hexToHueSat(accent) : dir.brand;
  const step = mode === "light" ? 80 : 110;
  // 第一个色块是主题默认色（不单独记颜色，换主题时跟着变），预设里与它相同的不再重复出现
  const swatches = [
    { name: tr`主题默认`, ...dir.brand, value: null },
    ...ACCENT_PRESETS.filter((p) => !sameColor(p, dir.brand)).map((p) => ({ ...p, value: brandRamp(p.hue, p.sat)[80] })),
  ];
  const custom = accent && !swatches.some((p) => sameColor(p, current)) ? accent : null;
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
      {swatches.map((p) => {
        const color = brandRamp(p.hue, p.sat)[step];
        const on = sameColor(p, current);
        return (
          <Tooltip key={p.name} content={p.name} relationship="label">
            <button className={mergeClasses(s.swatch, on && s.swatchOn)} style={{ background: color, color: onColor(color) }} onClick={() => setAccent(p.value)} aria-pressed={on}>
              {on && <Checkmark16Filled />}
            </button>
          </Tooltip>
        );
      })}
      <Tooltip content={tr`自定义颜色`} relationship="label">
        <label className={mergeClasses(s.picker, !!custom && s.swatchOn)} style={custom ? { background: custom, color: onColor(custom), border: "none" } : undefined}>
          <Eyedropper20Regular />
          <input type="color" className={s.pickerInput} value={accent ?? brandRamp(dir.brand.hue, dir.brand.sat)[80]} onChange={(e) => setAccent(e.target.value)} aria-label={tr`自定义颜色`} />
        </label>
      </Tooltip>
    </div>
  );
}

/** 卡片样式：标题叠在封面上 / 标题在封面下方 */
export function CardStylePicker() {
  const s = useStyles();
  const cardStyle = useUi((x) => x.cardStyle);
  const setCardStyle = useUi((x) => x.setCardStyle);
  const dir = getDirection(useUi((x) => x.direction));
  const opts = [
    { id: "auto" as const, name: tr`跟随主题风格` },
    { id: "overlay" as const, name: tr`标题叠在封面上` },
    { id: "below" as const, name: tr`标题在封面下方` },
  ];
  return (
    <div className={s.row}>
      {opts.map((o) => (
        <button key={o.id} className={mergeClasses(s.tile, cardStyle === o.id && s.tileOn)} onClick={() => setCardStyle(o.id)} aria-pressed={cardStyle === o.id}>
          <span style={{ height: 70, display: "grid", placeItems: "center" }}>
            <span style={{ width: 72, borderRadius: 6, overflow: "hidden", background: "var(--b23-card)", boxShadow: "var(--b23-shadow)" }}>
              <span style={{ display: "block", height: 40, position: "relative", background: "linear-gradient(160deg, #c7cbd1, #8e949c)" }}>
                {(o.id === "overlay" || (o.id === "auto" && dir.card === "overlay")) && (
                  <span style={{ position: "absolute", left: 6, right: 14, bottom: 6, height: 5, borderRadius: 3, background: "rgba(255,255,255,.9)" }} />
                )}
              </span>
              {(o.id === "below" || (o.id === "auto" && dir.card === "below")) && (
                <span style={{ display: "block", padding: 5 }}>
                  <span style={{ display: "block", height: 5, width: "80%", borderRadius: 3, background: tokens.colorNeutralForeground3 }} />
                </span>
              )}
            </span>
          </span>
          {o.name}
        </button>
      ))}
    </div>
  );
}
