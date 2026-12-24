//! 变量目录（草案 02 §4）。编辑器完全由这份数据驱动（`naming.variables`），core 不出文案，只给 i18n 键。
//!
//! 原则上沿用 2.x 的变量名（`util/format/file_name.py:135-181` 的 40 个），调整见草案 02 §4.2：
//! `*_ts` 统一为秒；`section_id`（会员购）改名为 `lesson_section_id`；新增 `section_count`、`section_index`、
//! `index_in_section`、`order`、`index_in_group`、`batch_index`、`content_kind`；`number` 成为别名
//! （指向由规则选项决定，见 [`crate::ast::NumberAlias`]）。

use bili23_domain::NamingContext;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::value::{Value, VarType};

/// 内置变量目录的版本。
pub const CATALOG_VERSION: u32 = 1;

/// 变量分组。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum VarGroup {
    /// 常用
    Common,
    /// 标题
    Title,
    /// 序号
    Index,
    /// 时间
    Time,
    /// 标识
    Id,
    /// 来源
    Source,
    /// 媒体参数
    Media,
}

/// 求值时机（草案 02 §7.2）。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum EvalStage {
    /// 建任务时就能确定
    OnCreate,
    /// 选定码流后才能确定（画质、编码……）
    OnStreamSelected,
}

/// 变量在某个命名上下文中的可用性。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
#[schemars(rename = "VarAvailability")] // 与 domain 的 `Availability`（条目可用性）区分
pub enum Availability {
    /// 总有值
    Always,
    /// 有时有值
    Sometimes,
    /// 本类型下不可用
    Never,
}

/// 一个变量的定义。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct VarDef {
    /// 稳定的变量名
    pub name: String,
    /// 类型
    #[serde(rename = "type")]
    pub ty: VarType,
    /// 分组
    pub group: VarGroup,
    /// 名称的 i18n 键
    pub label_key: String,
    /// 说明的 i18n 键
    pub desc_key: String,
    /// 求值时机
    pub eval_stage: EvalStage,
    /// 示例值（没有真实数据时预览用）
    pub sample: Value,
    /// "总有值"的上下文；`None` 表示所有上下文
    pub always: Option<Vec<NamingContext>>,
    /// "有时有值"的上下文
    pub sometimes: Vec<NamingContext>,
    /// 自哪个目录版本起提供
    pub since: u32,
    /// 是否已废弃
    pub deprecated: bool,
}

impl VarDef {
    /// 新建一个在所有上下文中都可用的变量（测试和自定义目录用）。
    pub fn new(name: &str, ty: VarType, sample: Value) -> Self {
        Self {
            name: name.to_owned(),
            ty,
            group: VarGroup::Common,
            label_key: format!("naming.var.{name}.label"),
            desc_key: format!("naming.var.{name}.desc"),
            eval_stage: EvalStage::OnCreate,
            sample,
            always: None,
            sometimes: Vec::new(),
            since: CATALOG_VERSION,
            deprecated: false,
        }
    }

    /// 在给定上下文中的可用性。
    pub fn availability(&self, ctx: NamingContext) -> Availability {
        match &self.always {
            None => Availability::Always,
            Some(list) if list.contains(&ctx) => Availability::Always,
            Some(_) if self.sometimes.contains(&ctx) => Availability::Sometimes,
            Some(_) => Availability::Never,
        }
    }
}

/// 变量目录。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Catalog {
    /// 目录版本
    pub version: u32,
    /// 变量定义
    pub vars: Vec<VarDef>,
}

/// 内置目录的一行：(名字, 类型, 分组, 示例, always（None = 全部）, sometimes, 求值时机)。
type Row<'a> = (
    &'a str,
    VarType,
    VarGroup,
    Value,
    Option<&'a [NamingContext]>,
    &'a [NamingContext],
    EvalStage,
);

/// 2.x 变量名 → 3.x 变量名的改名表（草案 02 §4.2，`naming.import_v2` 使用）。
pub const RENAMED_FROM_V2: &[(&str, &str)] = &[("section_id", "lesson_section_id")];

impl Catalog {
    /// 由变量定义构造目录（测试、自定义场景用）。
    pub const fn new(vars: Vec<VarDef>) -> Self {
        Self {
            version: CATALOG_VERSION,
            vars,
        }
    }

    /// 查找变量。
    pub fn get(&self, name: &str) -> Option<&VarDef> {
        self.vars.iter().find(|v| v.name == name)
    }

    /// 内置目录。
    ///
    /// # Panics
    ///
    /// 不会 panic：示例时间戳是合法的常量。
    #[allow(clippy::too_many_lines)] // 一张数据表，拆开反而难读
    pub fn builtin() -> Self {
        use NamingContext::{
            Audio, Bangumi, Collection, Course, Favorite, History, Interactive, Normal, Part,
            Space, WatchLater, Weekly,
        };
        use VarGroup as G;
        use VarType::{Int, Text, Time};

        const UGC: &[NamingContext] = &[
            Normal,
            Part,
            Collection,
            Interactive,
            Favorite,
            Space,
            History,
            WatchLater,
            Weekly,
        ];
        const LISTS: &[NamingContext] = &[Favorite, Space, History, WatchLater];
        let ts = jiff::Timestamp::from_second(1_772_841_600).expect("合法的时间戳");
        let t = |s: &str| Value::Text(s.to_owned());
        let on_create = EvalStage::OnCreate;
        let rows: Vec<Row> = vec![
            (
                "leaf_title",
                Text,
                G::Common,
                t("03【墓地平原-西+艾拉克河】"),
                None,
                &[],
                on_create,
            ),
            (
                "parent_title",
                Text,
                G::Title,
                t("全收集、全流程、全剧情攻略"),
                Some(&[Part, Interactive]),
                &[Collection, Favorite, Space, History, WatchLater],
                on_create,
            ),
            (
                "source_title",
                Text,
                G::Title,
                t("稍后再看"),
                Some(&[History, WatchLater, Weekly, Audio]),
                &[],
                on_create,
            ),
            (
                "collection_title",
                Text,
                G::Title,
                t("艾尔登法环白金攻略"),
                Some(&[Collection]),
                LISTS,
                on_create,
            ),
            (
                "section_title",
                Text,
                G::Title,
                t("DLC黄金树幽影"),
                Some(&[]),
                &[Collection, Bangumi, Course],
                on_create,
            ),
            (
                "series_title",
                Text,
                G::Title,
                t("日语精讲高级班"),
                Some(&[Course]),
                &[],
                on_create,
            ),
            (
                "season_title",
                Text,
                G::Title,
                t("轻音少女 第二季"),
                Some(&[Bangumi]),
                &[],
                on_create,
            ),
            (
                "episode_title",
                Text,
                G::Title,
                t("第18话 主角！"),
                Some(&[Bangumi, Course]),
                &[],
                on_create,
            ),
            ("number", Int, G::Index, Value::Int(1), None, &[], on_create),
            ("order", Int, G::Index, Value::Int(1), None, &[], on_create),
            (
                "index_in_group",
                Int,
                G::Index,
                Value::Int(1),
                None,
                &[],
                on_create,
            ),
            (
                "batch_index",
                Int,
                G::Index,
                Value::Int(1),
                None,
                &[],
                on_create,
            ),
            (
                "p",
                Int,
                G::Index,
                Value::Int(3),
                Some(&[Part]),
                &[Collection, Favorite, Space, History, WatchLater],
                on_create,
            ),
            (
                "episode_number",
                Int,
                G::Index,
                Value::Int(18),
                Some(&[Bangumi, Course]),
                &[],
                on_create,
            ),
            (
                "season_number",
                Int,
                G::Index,
                Value::Int(2),
                Some(&[]),
                &[Bangumi],
                on_create,
            ),
            (
                "section_index",
                Int,
                G::Index,
                Value::Int(2),
                Some(&[]),
                &[Collection, Bangumi, Course],
                on_create,
            ),
            (
                "index_in_section",
                Int,
                G::Index,
                Value::Int(3),
                Some(&[]),
                &[Collection, Bangumi, Course],
                on_create,
            ),
            (
                "section_count",
                Int,
                G::Index,
                Value::Int(2),
                Some(&[]),
                &[Collection, Bangumi, Course],
                on_create,
            ),
            (
                "pub_time",
                Time,
                G::Time,
                Value::Time(ts),
                Some(&[]),
                &[
                    Normal,
                    Part,
                    Collection,
                    Interactive,
                    Bangumi,
                    Course,
                    Favorite,
                    Space,
                    History,
                    WatchLater,
                    Weekly,
                    Audio,
                ],
                on_create,
            ),
            (
                "pub_ts",
                Int,
                G::Time,
                Value::Int(1_772_841_600),
                Some(&[]),
                &[
                    Normal,
                    Part,
                    Collection,
                    Interactive,
                    Bangumi,
                    Course,
                    Favorite,
                    Space,
                    History,
                    WatchLater,
                    Weekly,
                    Audio,
                ],
                on_create,
            ),
            (
                "create_time",
                Time,
                G::Time,
                Value::Time(ts),
                None,
                &[],
                on_create,
            ),
            (
                "create_ts",
                Int,
                G::Time,
                Value::Int(1_772_841_600),
                None,
                &[],
                on_create,
            ),
            (
                "fav_time",
                Time,
                G::Time,
                Value::Time(ts),
                Some(&[Favorite]),
                &[],
                on_create,
            ),
            (
                "fav_ts",
                Int,
                G::Time,
                Value::Int(1_772_841_600),
                Some(&[Favorite]),
                &[],
                on_create,
            ),
            (
                "last_watched_time",
                Time,
                G::Time,
                Value::Time(ts),
                Some(&[History]),
                &[],
                on_create,
            ),
            (
                "last_watched_ts",
                Int,
                G::Time,
                Value::Int(1_772_841_600),
                Some(&[History]),
                &[],
                on_create,
            ),
            (
                "aid",
                Int,
                G::Id,
                Value::Int(115_056_436_060_087),
                Some(UGC),
                &[Bangumi],
                on_create,
            ),
            (
                "bvid",
                Text,
                G::Id,
                t("BV1sHePzWEbG"),
                Some(UGC),
                &[Bangumi],
                on_create,
            ),
            (
                "cid",
                Int,
                G::Id,
                Value::Int(31_809_079_869),
                Some(UGC),
                &[Bangumi, Course],
                on_create,
            ),
            (
                "ep_id",
                Int,
                G::Id,
                Value::Int(289_986),
                Some(&[Bangumi, Course]),
                &[],
                on_create,
            ),
            (
                "season_id",
                Int,
                G::Id,
                Value::Int(28_324),
                Some(&[Bangumi, Course]),
                &[],
                on_create,
            ),
            (
                "course_id",
                Int,
                G::Id,
                Value::Int(1_000_625_147),
                Some(&[]),
                &[Course],
                on_create,
            ),
            (
                "lesson_id",
                Int,
                G::Id,
                Value::Int(180_281_190_609_920),
                Some(&[]),
                &[Course],
                on_create,
            ),
            (
                "item_id",
                Int,
                G::Id,
                Value::Int(10_302_975),
                Some(&[]),
                &[Course],
                on_create,
            ),
            (
                "lesson_section_id",
                Int,
                G::Id,
                Value::Int(9),
                Some(&[]),
                &[Course],
                on_create,
            ),
            (
                "content_kind",
                Text,
                G::Source,
                t("ugc"),
                None,
                &[],
                on_create,
            ),
            (
                "uploader",
                Text,
                G::Source,
                t("UP主昵称"),
                Some(&[]),
                &[
                    Normal,
                    Part,
                    Collection,
                    Interactive,
                    Course,
                    Favorite,
                    Space,
                    History,
                    WatchLater,
                    Weekly,
                    Audio,
                ],
                on_create,
            ),
            (
                "uploader_uid",
                Int,
                G::Source,
                Value::Int(12_345_678),
                Some(&[]),
                &[
                    Normal,
                    Part,
                    Collection,
                    Interactive,
                    Course,
                    Favorite,
                    Space,
                    History,
                    WatchLater,
                    Weekly,
                    Audio,
                ],
                on_create,
            ),
            (
                "favorites_name",
                Text,
                G::Source,
                t("默认收藏夹"),
                Some(&[Favorite]),
                &[],
                on_create,
            ),
            (
                "favorites_id",
                Int,
                G::Source,
                Value::Int(12_345_678),
                Some(&[Favorite]),
                &[],
                on_create,
            ),
            (
                "favorites_owner",
                Text,
                G::Source,
                t("用户昵称"),
                Some(&[Favorite]),
                &[],
                on_create,
            ),
            (
                "favorites_owner_id",
                Int,
                G::Source,
                Value::Int(12_345_678),
                Some(&[Favorite]),
                &[],
                on_create,
            ),
            (
                "space_owner",
                Text,
                G::Source,
                t("用户昵称"),
                Some(&[Space]),
                &[],
                on_create,
            ),
            (
                "space_owner_id",
                Int,
                G::Source,
                Value::Int(12_345_678),
                Some(&[Space]),
                &[],
                on_create,
            ),
            (
                "video_quality",
                Text,
                G::Media,
                t("1080P"),
                Some(&[]),
                &[
                    Normal,
                    Part,
                    Collection,
                    Interactive,
                    Bangumi,
                    Course,
                    Favorite,
                    Space,
                    History,
                    WatchLater,
                    Weekly,
                ],
                EvalStage::OnStreamSelected,
            ),
            (
                "video_codec",
                Text,
                G::Media,
                t("HEVC"),
                Some(&[]),
                &[
                    Normal,
                    Part,
                    Collection,
                    Interactive,
                    Bangumi,
                    Course,
                    Favorite,
                    Space,
                    History,
                    WatchLater,
                    Weekly,
                ],
                EvalStage::OnStreamSelected,
            ),
            (
                "audio_quality",
                Text,
                G::Media,
                t("192K"),
                Some(&[]),
                &[
                    Normal,
                    Part,
                    Collection,
                    Interactive,
                    Bangumi,
                    Course,
                    Favorite,
                    Space,
                    History,
                    WatchLater,
                    Weekly,
                    Audio,
                ],
                EvalStage::OnStreamSelected,
            ),
        ];
        let vars = rows
            .into_iter()
            .map(
                |(name, ty, group, sample, always, sometimes, eval_stage)| VarDef {
                    group,
                    eval_stage,
                    always: always.map(<[NamingContext]>::to_vec),
                    sometimes: sometimes.to_vec(),
                    ..VarDef::new(name, ty, sample)
                },
            )
            .collect();
        Self::new(vars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_is_consistent() {
        let c = Catalog::builtin();
        let mut names: Vec<&str> = c.vars.iter().map(|v| v.name.as_str()).collect();
        let n = names.len();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), n, "变量名重复");
        for v in &c.vars {
            assert_eq!(v.sample.var_type(), v.ty, "{} 的示例值类型不符", v.name);
            assert!(v.label_key.starts_with("naming.var."));
        }
        // 2.x 的 40 个变量（section_id 改名为 lesson_section_id）全部保留
        let v2 = [
            "pub_time",
            "pub_ts",
            "create_time",
            "create_ts",
            "fav_time",
            "fav_ts",
            "last_watched_time",
            "last_watched_ts",
            "number",
            "uploader",
            "uploader_uid",
            "video_quality",
            "audio_quality",
            "video_codec",
            "aid",
            "bvid",
            "cid",
            "ep_id",
            "season_id",
            "course_id",
            "lesson_id",
            "item_id",
            "section_id",
            "leaf_title",
            "parent_title",
            "source_title",
            "section_title",
            "collection_title",
            "series_title",
            "season_title",
            "episode_title",
            "season_number",
            "episode_number",
            "p",
            "favorites_name",
            "favorites_id",
            "favorites_owner",
            "favorites_owner_id",
            "space_owner",
            "space_owner_id",
        ];
        assert_eq!(v2.len(), 40);
        for name in v2 {
            let name = RENAMED_FROM_V2
                .iter()
                .find(|(o, _)| *o == name)
                .map_or(name, |(_, n)| *n);
            assert!(c.get(name).is_some(), "缺少变量 {name}");
        }
    }

    #[test]
    fn availability_matrix() {
        let c = Catalog::builtin();
        let fav = c.get("favorites_name").unwrap();
        assert_eq!(
            fav.availability(NamingContext::Favorite),
            Availability::Always
        );
        assert_eq!(fav.availability(NamingContext::Space), Availability::Never);
        let p = c.get("p").unwrap();
        assert_eq!(p.availability(NamingContext::Part), Availability::Always);
        assert_eq!(
            p.availability(NamingContext::Space),
            Availability::Sometimes
        );
        assert_eq!(p.availability(NamingContext::Bangumi), Availability::Never);
        assert_eq!(
            c.get("leaf_title")
                .unwrap()
                .availability(NamingContext::Audio),
            Availability::Always
        );
        assert_eq!(
            c.get("video_quality").unwrap().eval_stage,
            EvalStage::OnStreamSelected
        );
        assert!(c.get("section_id").is_none());
    }
}
