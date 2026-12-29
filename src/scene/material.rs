//! The shore and specimen share these IDs. The aquarium has its own materials.
//! build.rs also reads this table to name the same values in Metal.
macro_rules! materials {
    ($($name:ident = $id:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        #[repr(u8)]
        pub enum Material { $($name = $id),+ }

        impl Material {
            pub const ALL: &[Self] = &[$(Self::$name),+];
            pub fn decode(value: f32) -> Option<Self> {
                let id = value as u8;
                if value != f32::from(id) { return None; }
                match id {
                    $($id => Some(Self::$name),)+
                    _ => None,
                }
            }

            pub const fn raw(self) -> f32 { self as u8 as f32 }
        }
    };
}

materials! {
    Pavement = 0,
    Building = 1,
    Bark = 2,
    Butterbur = 3,
    Appendage = 4,
    Eye = 5,
    Trilobite = 6,
    TailBlade = 7,
    TrilobiteLimb = 8,
    Litter = 9,
    Stone = 10,
    Pole = 11,
    Steel = 12,
    Cable = 13,
    Porcelain = 14,
    Enamel = 15,
    Transformer = 16,
    Curb = 17,
    Grit = 18,
    Soil = 19,
    Sprig = 20,
    CutWood = 21,
    ShootLeaf = 22,
    Window = 23,
    Railing = 24,
    Laundry = 25,
    Understorey = 26,
    CrownLeaf = 27,
    Twig = 28,
    Manhole = 29,
    Cuticle = 30,
    LobeRoot = 31,
    LobeBlade = 32,
    TailRoot = 33,
    DorsalPlate = 34,
    SidePlate = 35,
    Mouth = 36,
    Pikaia = 37,
}

impl Material {
    // The small stone under the mounted trilobite is the only scenery
    // material used by the specimen viewer.
    pub fn specimen(self) -> bool {
        use Material::*;
        matches!(
            self,
            Stone
                | Appendage
                | Eye
                | Trilobite
                | TailBlade
                | TrilobiteLimb
                | Cuticle
                | LobeRoot
                | LobeBlade
                | TailRoot
                | DorsalPlate
                | SidePlate
                | Mouth
                | Pikaia
        )
    }

    pub fn wind(self) -> bool {
        matches!(
            self,
            Self::Butterbur | Self::Sprig | Self::ShootLeaf | Self::CrownLeaf | Self::Twig
        )
    }
    pub fn membrane(self) -> bool {
        matches!(self, Self::TailBlade | Self::LobeBlade)
    }
}
