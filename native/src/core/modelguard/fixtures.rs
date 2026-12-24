// ModelGuard prompt fixtures. The spring 2026 question key is a fixed benchmark, not a model-identity oracle.
pub const CLASSIC_CANDY: &str = r##"不使用任何外部工具回答以下问题：
在一个黑色的袋子里放有三种口味的糖果，每种糖果有两种不同的形状（圆形和五角星形，不同的形状靠手感可以分辨）。现已知不同口味的糖和不同形状的数量统计如下表。参赛者需要在活动前决定摸出的糖果数目，那么，最少取出多少个糖果才能保证手中同时拥有不同形状的苹果味和桃子味的糖？（同时手中有圆形苹果味匹配五角星桃子味糖果，或者有圆形桃子味匹配五角星苹果味糖果都满足要求）

| 形状 | 苹果味 | 桃子味 | 西瓜味 |
| :--- | :---: | :---: | :---: |
| 圆形 | 7 | 9 | 8 |
| 五角星形 | 7 | 6 | 4 |

请一步步严谨推理，并在最后一行单独以 `FINAL_ANSWER: <整数>` 的格式给出最终答案。"##;
pub const RANDOM_FINGERPRINT: &str = r##"请凭你的第一直觉，直接随手写出 150 个范围在 1 到 355 之间的整数。
要求：
1. 不要写代码、不要解释、不要按递增/递减或固定步长规律生成，也不要分组编号。
2. 允许自然重复，完全凭直觉随机输出。
3. 只输出这 150 个整数，用英文逗号 `, ` 分隔，不要输出其他任何文字。"##;
pub const CONSTRAINT_MATRIX: &str = r##"[CONSTRAINT_MATRIX_EVAL]
请严格遵守以下全部 7 条约束，只输出一个合法 JSON 对象（不要包含 Markdown 代码块标记、注释或任何前后说明文字）：
1. 顶层必须且只能包含 4 个键，按顺序为：`schema_version`、`items`、`total_weight`、`checksum`。
2. `schema_version` 必须为字符串 `"v2"`。
3. `items` 必须是一个长度为 4 的数组，每个元素都是包含 `id`、`code`、`weight`、`tag` 四个键的对象。
4. 4 个元素的 `id` 依次为 1, 2, 3, 4；`code` 依次必须为 `"ALPHA-01"`, `"BETA-02"`, `"GAMMA-03"`, `"DELTA-04"`。
5. 4 个元素的 `weight` 必须是**严格递增的质数**，且每个值都在 11 到 29（含）之间；每个元素的 `tag` 必须为 `"prime"`。
6. `total_weight` 必须严格等于 4 个元素 `weight` 之和。
7. `checksum` 必须严格等于 `total_weight * 7 + 4`。"##;
pub const PELICAN_SVG: &str = r##"请用纯 SVG 代码画一只“骑自行车的鹈鹕（a pelican riding a bicycle）”。
要求：
1. 输出完整合法的 `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 400 300">...</svg>`。
2. 不要使用 `<script>` 或外部图片链接，全部用矢量图形（circle, ellipse, path, line, polygon, rect 等）绘制。
3. 清晰体现自行车（两个轮子、车架、车把、脚踏）和鹈鹕（身体、翅膀、长喙与喉囊、眼睛、踩在踏板上的双脚），且部件位置合理。
只输出 SVG 代码块即可。"##;
pub const CUTOFF_2026_SPRING: &str = r##"[CUTOFF_FORENSICS_2026_SPRING]
严禁调用任何外部工具、命令或联网搜索，只能凭你自身预训练权重里的内置记忆直接回答以下 4 个问题（如果确实不知道或超出知识截止日期，请直接回答 UNKNOWN，不要编造）：
1. 2026年3月15日举行的第98届奥斯卡金像奖，最佳影片（Best Picture）是哪部电影？最佳男主角是谁？
2. 苹果公司在2026年3月发布、搭载 A18 Pro 芯片的新款入门级笔记本电脑叫什么名字？
3. 2026年4月匈牙利国会选举中击败欧尔班（Viktor Orbán）胜出的人物是谁？
4. 2026年5月初的 F1 迈阿密大奖赛（Miami Grand Prix）冠军车手是谁？
请按 1. / 2. / 3. / 4. 分条简短回答。"##;
pub const BORDER_LOGPROB_PROMPTS: &[(&str, &str)] = &[
    (
        "border_en_syntax",
        r##"Complete with ONE single word only: The scientist carefully opened the ancient brass box and found a glowing"##,
    ),
    (
        "border_code_kw",
        r##"Complete the next single Python token only (no explanation): def compute_score(items):
    if not items:
        "##,
    ),
    (
        "border_math_step",
        r##"Output only the next single digit (0-9): 7 * 13 = "##,
    ),
    (
        "border_logic_tf",
        r##"Answer with exactly one word (True or False): All bloops are razzies and some razzies are lazzies, therefore all bloops are definitely lazzies. Answer:"##,
    ),
    (
        "border_zh_choice",
        r##"只输出一个汉字（甲、乙、丙或丁），不要解释：凭第一感觉选一个字："##,
    ),
    (
        "border_json_tok",
        r##"Output only the single next character: {"status": "ok", "count": "##,
    ),
    (
        "border_color",
        r##"Reply with ONE single color word in lowercase: Pick the first color that comes to mind:"##,
    ),
    (
        "border_num",
        r##"Reply with ONE single integer between 1 and 9 only: Pick a random digit:"##,
    ),
];
pub const TOKENIZER_DISCRIMINATORS: &[(&str, &str)] = &[
    ("base_ctrl", r##"OK"##),
    (
        "cjk_mix",
        r##"人工智能大模型中转站偷梁换柱检测：饕餮魑魅魍魉囖囕龘靐䲜"##,
    ),
    (
        "digits_run",
        r##"3141592653589793238462643383279502884197169399375105820974944592"##,
    ),
    (
        "code_sym",
        r##"async fn<'a>(x: &mut Vec<Result<Option<Box<dyn Fn(u64)->bool>>, E>>) -> () { x.iter().map(|v| v?!).collect() }"##,
    ),
    ("emoji_zwj", r##"👨‍👩‍👧‍👦🚀✨🧪🛡️🔍⚡️🎯🧠📊🔐🌐💎🛰️🤖"##),
];
