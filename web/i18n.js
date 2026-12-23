import { en } from "./i18n_en.js?v=20261223f";
import { ru } from "./i18n_ru.js?v=20261223f";
import { zh } from "./i18n_zh.js?v=20261223f";

const STRINGS = { en, ru, zh };

// A saved choice wins; an unknown saved value falls back to the browser
// language instead of breaking every lookup.
export const LANGS = ["en", "ru", "zh"];
export const LANG_LABELS = { en: "EN", ru: "RU", zh: "中文" };

const savedLang = localStorage.getItem("stadia-lang");
const browserLang = navigator.language?.toLowerCase() || "";
let lang = LANGS.includes(savedLang)
  ? savedLang
  : browserLang.startsWith("zh")
    ? "zh"
    : browserLang.startsWith("ru")
      ? "ru"
      : "en";

export const getLang = () => lang;
export const setLang = (next) => {
  lang = next;
  localStorage.setItem("stadia-lang", lang);
};
export const locale = () => ({ ru: "ru-RU", zh: "zh-CN" })[lang] ?? "en-GB";
export const t = (key) => STRINGS[lang][key] ?? STRINGS.en[key] ?? key;

export const fmtBytes = (n) => n.toLocaleString(locale()).replace(/,/g, " ");
export const fmtSize = (n) => `${fmtBytes(n)} ${t("bytesUnit")}`;
export const fmtMB = (n) =>
  `${(n / 1e6).toFixed(2).replace(".", lang === "ru" ? "," : ".")} ${lang === "ru" ? "МБ" : "MB"}`;
export const fmtMs = (v) => v.toFixed(1).replace(".", lang === "ru" ? "," : ".");

// Build stamps are stored in UTC ("2026-12-22 00:02 UTC"); show the
// user's local time next to it so freshness is obvious at a glance.
export function buildTimes(built) {
  const m = /^(\d{4})-(\d{2})-(\d{2}) (\d{2}):(\d{2}) UTC$/.exec(built || "");
  if (!m) return null;
  const date = new Date(Date.UTC(+m[1], +m[2] - 1, +m[3], +m[4], +m[5]));
  const pad = (n) => String(n).padStart(2, "0");
  const tz =
    new Intl.DateTimeFormat(locale(), { timeZoneName: "shortOffset" })
      .formatToParts(date)
      .find((part) => part.type === "timeZoneName")?.value || "";
  const sameDay =
    date.getFullYear() === +m[1] &&
    date.getMonth() + 1 === +m[2] &&
    date.getDate() === +m[3];
  const local =
    (sameDay
      ? ""
      : `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())} `) +
    `${pad(date.getHours())}:${pad(date.getMinutes())}${tz ? ` ${tz}` : ""}`;
  const diffMin = Math.round((date - Date.now()) / 60000);
  const abs = Math.abs(diffMin);
  const units = {
    en: ["m", "h", "d"],
    ru: ["мин", "ч", "д"],
    zh: ["分钟", "小时", "天"],
  }[lang];
  const [amount, unit] =
    abs < 60
      ? [abs, units[0]]
      : abs < 60 * 24
        ? [Math.round(abs / 60), units[1]]
        : [Math.round(abs / 1440), units[2]];
  const relative =
    lang === "zh"
      ? `${amount} ${unit}${diffMin <= 0 ? "前" : "后"}`
      : diffMin <= 0
        ? lang === "ru"
          ? `${amount} ${unit} назад`
          : `${amount}${unit} ago`
        : lang === "ru"
          ? `через ${amount} ${unit}`
          : `in ${amount}${unit}`;
  return { local, relative };
}
