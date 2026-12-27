---
name: irrigation-check
description: 根据果园各地块的灌溉记录识别缺水、漏浇和异常用水量。Compare orchard irrigation readings across plots.
use-when: 对比浇水记录，按地块汇总灌溉异常
avoid-when: 修改阀门,开启水泵
deliverables: 异常地块清单
side-effects: read-only
---

Use the supplied readings only. Compare similar plots over the same time window. List missing data separately and report the evidence for each anomaly. Do not change any device settings.
