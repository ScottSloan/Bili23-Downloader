/**
 * 外观选择器：主题风格、强调色、卡片样式。设置页与 Demo 控制台共用。
 */
import { Button, Tooltip, makeStyles, mergeClasses, tokens } from "@fluentui/react-components";
import { Checkmark16Filled, Eyedropper20Regular, ArrowReset20Regular } from "@fluentui/react-icons";
import { ACCENT_PRESETS, DIRECTIONS, brandRamp, getDirection, hexToHueSat, shadowFor, surfacesFor } from "../theme/directions";
import { useUi } from "../store";
import { useEffective } from "../theme/context";

const useStyles = makeStyles({
  row: { display: "flex", gap: "10px", flexWrap: "wrap" },
  tile: {
    display: "grid",
    gap: "6px",
    padding: "6px",
    borderRadius: "var(--b23-r-l)",
    border: `1px solid ${tokens.colorNeutralStroke2}`,
    background: "transparent",
    color: "inherit",
    fontFamily: "inherit",
    fontSize: tokens.fontSizeBase200,
    cursor: "pointer",
    textAlign: "center",
    ":hover": { background: tokens.colorSubtleBackgroundHover },
  },
  tileOn: { border: "1px solid var(--b23-brand)", boxShadow: "0 0 0 1px var(--b23-brand)" },
  mini: { width: "112px", height: "70px", borderRadius: "6px", overflow: "hidden", position: "relative", display: "grid" },
  swatch: {
    width: "28px",
    height: "28px",
    borderRadius: "50%",
    border: "2px solid transparent",
    cursor: "pointer",
    display: "grid",
    placeItems: "center",
    color: "#fff",
    padding: 0,
    outline: "none",
    ":focus-visible": { boxShadow: `0 0 0 2px ${tokens.colorStrokeFocus2}` },
  },
  swatchOn: { boxShadow: `0 0 0 2px ${tokens.colorNeutralBackground1}, 0 0 0 4px var(--b23-brand)` },
  picker: { position: "relative", width: "28px", height: "28px", borderRadius: "50%", overflow: "hidden", border: `1px dashed ${tokens.colorNeutralStroke1}`, display: "grid", placeItems: "center" },
  pickerInput: { position: "absolute", inset: "-8px", opacity: 0, cursor: "pointer" },
});

/** 主题风格：两张缩略示意图 */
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
                <span style={{ display: "grid", gap: 4, alignContent: "start", padding: expanded ? "8px 4px" : "8px 4px" }}>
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

/** 强调色：预设色板 + 自由取色 + 恢复默认 */
export function AccentPicker() {
  const s = useStyles();
  const accent = useUi((x) => x.accent);
  const setAccent = useUi((x) => x.setAccent);
  const dir = getDirection(useUi((x) => x.direction));
  const { mode } = useEffective();
  const current = accent ? hexToHueSat(accent) : dir.brand;
  const step = mode === "light" ? 80 : 110;
  const isPreset = (h: number, sat: number) => Math.abs(current.hue - h) < 2 && Math.abs(current.sat - sat) < 2;
  return (
    <div style={{ display: "flex", alignItems: "center", gap: 10, flexWrap: "wrap" }}>
      {ACCENT_PRESETS.map((p) => {
        const color = brandRamp(p.hue, p.sat)[step];
        const on = isPreset(p.hue, p.sat);
        return (
          <Tooltip key={p.name} content={p.name} relationship="label">
            <button
              className={mergeClasses(s.swatch, on && s.swatchOn)}
              style={{ background: color }}
              onClick={() => setAccent(brandRamp(p.hue, p.sat)[80])}
              aria-pressed={on}
            >
              {on && <Checkmark16Filled />}
            </button>
          </Tooltip>
        );
      })}
      <Tooltip content="自定义颜色" relationship="label">
        <label className={s.picker} style={accent && !ACCENT_PRESETS.some((p) => isPreset(p.hue, p.sat)) ? { background: accent, border: "none" } : undefined}>
          <Eyedropper20Regular />
          <input type="color" className={s.pickerInput} value={accent ?? brandRamp(dir.brand.hue, dir.brand.sat)[80]} onChange={(e) => setAccent(e.target.value)} aria-label="自定义强调色" />
        </label>
      </Tooltip>
      {accent && (
        <Button size="small" appearance="subtle" icon={<ArrowReset20Regular />} onClick={() => setAccent(null)}>
          恢复风格默认色
        </Button>
      )}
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
    { id: "auto" as const, name: `跟随主题风格（${dir.card === "overlay" ? "叠在封面上" : "封面下方"}）` },
    { id: "overlay" as const, name: "标题叠在封面上" },
    { id: "below" as const, name: "标题在封面下方" },
  ];
  return (
    <div className={s.row}>
      {opts.map((o) => (
        <button key={o.id} className={mergeClasses(s.tile, cardStyle === o.id && s.tileOn)} onClick={() => setCardStyle(o.id)} aria-pressed={cardStyle === o.id}>
          <span style={{ width: 112, height: 70, display: "grid", placeItems: "center" }}>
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
