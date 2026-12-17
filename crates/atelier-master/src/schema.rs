//! 只投影旧版编辑器使用的列，保留未知的尾列兼容性。
use crate::{master_memory::MasterMemory, Error, Result};
use rmpv::Value;
use serde_json::Value as Json;

struct Row<'a> {
    table: &'static str,
    cells: &'a [Value],
}
impl Row<'_> {
    fn error(&self, column: usize) -> Error {
        Error::Column {
            table: self.table,
            column,
        }
    }
    fn get(&self, col: usize) -> Result<&Value> {
        self.cells.get(col).ok_or_else(|| self.error(col))
    }
    fn int(&self, col: usize) -> Result<i64> {
        self.get(col)?.as_i64().ok_or_else(|| self.error(col))
    }
    fn text(&self, col: usize) -> Result<String> {
        self.get(col)?
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| self.error(col))
    }
    fn ids(&self, col: usize) -> Result<Vec<i64>> {
        self.get(col)?
            .as_array()
            .ok_or_else(|| self.error(col))?
            .iter()
            .map(|v| v.as_i64().ok_or_else(|| self.error(col)))
            .collect()
    }
    fn json(&self, col: usize) -> Result<Json> {
        Ok(serde_json::to_value(self.get(col)?)?)
    }
}

macro_rules! table {
    ($name:ident, $row:ident, $($field:ident : $ty:ty = $expr:expr),+ $(,)?) => {
        #[derive(Debug, Clone)]
        pub struct $name {
            $(pub $field: $ty),+
        }
        impl $name {
            pub const TABLE: &'static str = stringify!($name);

            pub fn read(master: &MasterMemory<'_>) -> Result<Vec<Self>> {
                master.table(Self::TABLE)?.iter().map(|v| {
                    let $row = Row {
                        table: Self::TABLE,
                        cells: v.as_array().ok_or(Error::Format(concat!(stringify!($name), " 行不是数组")))?,
                    };
                    Ok(Self { $($field: $expr),+ })
                }).collect()
            }
        }
    };
}

table!(BaseCardMaster, r,
    id: i64 = r.int(Self::ID)?,
    typ: i64 = r.int(Self::TYPE)?,
    job: i64 = r.int(Self::JOB)?,
    cost: i64 = r.int(Self::COST)?,
    rar: i64 = r.int(Self::RARITY)?,
    stats: [Json; 4] = [r.json(Self::TRAITS)?, r.json(Self::ATTACK)?, r.json(Self::HP)?, r.json(Self::UNUSED)?],
    links: Vec<i64> = r.ids(Self::LINKS)?,
    secondary: Vec<i64> = r.ids(Self::SECONDARY)?,
    references: Vec<i64> = r.ids(Self::REFERENCES)?,
);
impl BaseCardMaster {
    pub const ID: usize = 0;
    pub const TYPE: usize = 1;
    pub const JOB: usize = 2;
    pub const TRAITS: usize = 3;
    pub const COST: usize = 4;
    pub const ATTACK: usize = 5;
    pub const HP: usize = 6;
    pub const UNUSED: usize = 7;
    pub const RARITY: usize = 8;
    pub const LINKS: usize = 9;
    pub const SECONDARY: usize = 10;
    pub const REFERENCES: usize = 11;
    pub fn catalog_links(&self) -> impl Iterator<Item = i64> + '_ {
        self.links.iter().chain(&self.secondary).copied()
    }
}

table!(CardMaster, r,
    id: i64 = r.int(Self::ID)?,
    base: i64 = r.int(Self::BASE)?,
    resource: i64 = r.int(Self::RESOURCE)?,
    pack: i64 = r.int(Self::PACK)?,
    text: i64 = r.int(Self::TEXT)?,
    group: i64 = r.int(Self::GROUP)?,
    pair: i64 = r.int(Self::PAIR)?,
);
impl CardMaster {
    pub const ID: usize = 0;
    pub const BASE: usize = 1;
    pub const RESOURCE: usize = 2;
    pub const PACK: usize = 3;
    pub const TEXT: usize = 4;
    pub const GROUP: usize = 6;
    pub const PAIR: usize = 7;
}

table!(CardResourceMaster, r,
    id: i64 = r.int(Self::ID)?,
    art: Value = r.get(Self::ART)?.clone(),
    base_uv: Value = r.get(Self::BASE_UV)?.clone(),
    voice: String = r.text(Self::VOICE)?,
);
impl CardResourceMaster {
    pub const ID: usize = 0;
    pub const ART: usize = 1;
    pub const BASE_UV: usize = 2;
    pub const UV_START: usize = 26;
    pub const STATE_COUNT: usize = 3;
    pub const UV_PER_STATE: usize = 4;
    pub const UV_COUNT: usize = Self::STATE_COUNT * Self::UV_PER_STATE;
    pub const VOICE: usize = Self::UV_START + Self::UV_COUNT;
    pub const PLAY: usize = 39;
    pub const ATTACK: usize = 41;
    pub const EVO_ATTACK: usize = 42;
    pub const EVOLVE: usize = 43;
    pub const DESTROY: usize = 45;
    pub const EVO_DESTROY: usize = 46;
    pub const TOKEN_DESTROY: usize = 47;
    pub const SKILL: usize = 48;
    pub const EVO_SKILL: usize = 49;
    pub const ACTION: usize = 50;
    pub fn art_name(&self) -> String {
        self.art
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| self.art.to_string())
    }
}

table!(CardText, r,
    id: i64 = r.int(Self::ID)?,
    name: String = r.text(Self::NAME)?,
    description: String = r.text(Self::DESCRIPTION)?,
);
impl CardText {
    pub const ID: usize = 0;
    pub const NAME: usize = 1;
    pub const DESCRIPTION: usize = 2;
}

table!(MasterTextLabel, r,
    key: String = r.text(Self::KEY)?,
    text: String = r.text(Self::TEXT)?,
);
impl MasterTextLabel {
    pub const KEY: usize = 0;
    pub const TEXT: usize = 1;
}

table!(SkillMaster, r, id: i64 = r.int(Self::ID)?, owner: i64 = r.int(Self::OWNER)?);
impl SkillMaster {
    pub const ID: usize = 0;
    pub const OWNER: usize = 4;
}

table!(HomeIllustrationMaster, r, id: i64 = r.int(Self::ID)?);
impl HomeIllustrationMaster {
    pub const ID: usize = 0;
}

table!(CardStyleResource, r,
    style: i64 = r.int(Self::STYLE)?,
    card: i64 = r.int(Self::CARD)?,
    resource: i64 = r.int(Self::RESOURCE)?,
);
impl CardStyleResource {
    pub const STYLE: usize = 0;
    pub const CARD: usize = 1;
    pub const RESOURCE: usize = 2;
}
