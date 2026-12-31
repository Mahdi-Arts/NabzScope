# NabzScope — edition scope

An independent, maintainable multilingual development project derived from of [TLIG Benchmark](https://github.com/TheLinuxITGuy/tlig-benchmark), with first-class Fedora COSMIC support.

## Baseline and attribution

NabzScope is maintained by [Mahdi Baghebanpour (Mahdi-Arts)](https://github.com/Mahdi-Arts). [The Linux IT Guy](https://github.com/TheLinuxITGuy/tlig-benchmark) remains credited as creator of the original project. The in-app release checker uses the independent NabzScope repository and does not advertise unrelated upstream binaries.

The original development lineage starts from upstream Rust commit `17f18b4d3c3e698770ee6011fb4858a0091b66ae` (version 0.1.0). The upstream project later changed its implementation language; this repository preserves the established, tested Rust implementation. The upstream `main` branch remains available separately. Original authorship and the MIT license are preserved. Any additional assets or dependencies retain their respective license notices.

## Priorities

1. Fourteen locale catalogs: en, fa, ar, tr, de, fr, es, ru, zh, it, pt-BR, ur, ja, hi. Proper right-to-left layout for fa/ar and mixed-direction text, with on-demand installed system fonts for other scripts.
2. 17 popout skins, including upstream designs, 13 themes and 14 screensavers, based on the existing skin system, and an offline contextual help guide for every page and control.
3. Clear, read-only Fedora/COSMIC and hardware/network measurements; distinguish unavailable readings from zero and do not claim link aggregation without measurement.
4. Reproducible, native RPM packaging and verification, with no background services or elevated runtime permissions by default.
5. An optional, local-first integration example using the existing JSON output; never send telemetry by default.

## Compatibility and privacy

- Unchanged benchmark workloads, scoring formulas and measurement behavior; no unreviewed updates to benchmark methodology.
- Preserve the existing application and its settings during testing. Release only after independent build, license, localization, and visual acceptance checks.
- Do not commit machine telemetry, real recordings, personal configuration, credentials, or unpublished system reports to this public repository.
- No analytics, cloud dependency, or automatic remote exposure added by this edition.

Status: independent development repository; not a release or installation recommendation yet. See [release acceptance](release-acceptance.md) for precise gates.

---

## فارسی

نبض‌اسکوپ پروژه‌ای مستقل با حفظ مجوز و انتساب TLIG Benchmark است. هدف آن بومی‌سازی کامل چهارده زبان، راست‌چین، هفده پوسته و سیزده تم، راهنمای درون‌برنامه‌ای آفلاین، سازگاری بومی با Fedora COSMIC و بسته‌بندی قابل اعتماد است؛ نه بازنویسی موتور اصلی یا تغییر امتیازدهی آزمون‌ها. مجوز MIT و اعتبار سازنده حفظ می‌شوند. داده‌های شخصی و گزارش واقعی دستگاه وارد این مخزن عمومی نمی‌شوند. این مخزن تا پایان آزمون‌ها نسخهٔ توسعه است.
