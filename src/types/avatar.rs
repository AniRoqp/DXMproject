// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Avatars: the look, the items it is made of, and the tabs of the avatar page.

use serde_json::Value;

use super::{Creator, Rgb};

/// A body and everything on it.
#[derive(Clone, Debug, PartialEq)]
pub struct AvatarLook {
    pub rig: Rig,
    pub build: Build,
    pub colors: BodyColors,
    /// What was put on last is at the end.
    pub worn: Vec<Wearable>,
}

#[cfg(test)]
impl AvatarLook {
    /// A grey body of the usual size with these things on.
    pub fn wearing(worn: Vec<Wearable>) -> Self {
        Self { rig: Rig::R15, build: Build::NORMAL, colors: BodyColors([[163, 162, 165]; 6]), worn }
    }
}

/// How many parts the body moves in: 6, or 15. Only the second can change its build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rig {
    R6,
    R15,
}

impl Rig {
    /// Roblox's word for it, which the user reads as well.
    pub const fn word(self) -> &'static str {
        match self {
            Self::R6 => "R6",
            Self::R15 => "R15",
        }
    }
}

/// How the body is built, compared to a normal one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Build {
    pub height: f32,
    pub width: f32,
    /// Follows `width`.
    pub depth: f32,
    pub head: f32,
    /// From 0 for a body of blocks to 1 for a lifelike one.
    pub body_type: f32,
    /// From 0 to 1, and only to be seen in a lifelike body.
    pub proportion: f32,
}

impl Build {
    pub const NORMAL: Self = Self { height: 1.0, width: 1.0, depth: 1.0, head: 1.0, body_type: 0.0, proportion: 0.0 };
}

/// Head, torso, right arm, left arm, right leg, left leg. Others count on this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BodyColors(pub [Rgb; 6]);

/// One of the skin colours Roblox suggests.
#[derive(Clone, Debug)]
pub struct SkinTone {
    pub name: String,
    pub color: Rgb,
}

/// Something to wear.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wearable {
    pub id: u64,
    pub kind: ItemKind,
    pub name: String,
    pub picture: String,
    pub creator: Creator,
    /// In Robux. `None`: free, or not for sale.
    pub price: Option<u64>,
    /// Where and how it is worn, as Roblox sent it. It goes back the same way, so it is not touched.
    pub meta: Option<Value>,
}

/// A hat, a shirt and so on. Either field may be all there is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemKind {
    /// Roblox's number for it. 0 is unknown.
    pub id: u64,
    /// Roblox's word for it, like `HairAccessory`.
    pub name: String,
}

/// A look that can be put on at once.
#[derive(Clone, Debug)]
pub struct Outfit {
    pub id: u64,
    pub name: String,
    pub picture: String,
    /// Saved by the user. The others are bought characters, which can only be worn.
    pub own: bool,
}

choices! {
    pub enum AvatarTab {
        Wearing = "Wearing",
        Outfits = "Outfits",
        Accessories = "Accessories",
        Hair = "Hair",
        Shirts = "Shirts",
        Pants = "Pants",
        TShirts = "T-Shirts",
        Layered = "Layered",
        Faces = "Faces & Heads",
        BodyParts = "Body Parts",
        Animations = "Animations",
        Body = "Body & Skin",
    }
}

impl AvatarTab {
    /// The kinds of items in this tab, the way Roblox's inventory wants to be asked for them.
    /// `None`: the tab is not a list of owned items, so there is nothing to load.
    #[rustfmt::skip]
    pub fn inventory_query(self) -> Option<&'static str> {
        Some(match self {
            Self::Wearing | Self::Outfits | Self::Body => return None,
            Self::Accessories => "Hat,FaceAccessory,NeckAccessory,ShoulderAccessory,FrontAccessory,BackAccessory,WaistAccessory",
            Self::Hair => "HairAccessory",
            Self::Shirts => "Shirt",
            Self::Pants => "Pants",
            Self::TShirts => "TShirt",
            Self::Layered => "ShirtAccessory,TShirtAccessory,PantsAccessory,JacketAccessory,SweaterAccessory,ShortsAccessory,LeftShoeAccessory,RightShoeAccessory,DressSkirtAccessory",
            Self::Faces => "Face,DynamicHead",
            Self::BodyParts => "Head,DynamicHead,Torso,LeftArm,RightArm,LeftLeg,RightLeg",
            Self::Animations => "IdleAnimation,WalkAnimation,RunAnimation,JumpAnimation,FallAnimation,ClimbAnimation,SwimAnimation",
        })
    }
}

choices! {
    /// Narrows down the Body Parts tab.
    pub enum BodyPartFilter {
        All = "All",
        Head = "Heads",
        Torso = "Torsos",
        LeftArm = "L Arms",
        RightArm = "R Arms",
        LeftLeg = "L Legs",
        RightLeg = "R Legs",
    }
}

impl BodyPartFilter {
    pub fn matches(self, kind: &ItemKind) -> bool {
        let (ids, names): (&[u64], &[&str]) = match self {
            Self::All => return true,
            Self::Head => (&[17, 79], &["Head", "DynamicHead"]),
            Self::Torso => (&[27], &["Torso"]),
            // Roblox counts the right arm first, but the left leg.
            Self::RightArm => (&[28], &["RightArm", "Right Arm"]),
            Self::LeftArm => (&[29], &["LeftArm", "Left Arm"]),
            Self::LeftLeg => (&[30], &["LeftLeg", "Left Leg"]),
            Self::RightLeg => (&[31], &["RightLeg", "Right Leg"]),
        };
        ids.contains(&kind.id) || names.contains(&kind.name.as_str())
    }
}

choices! {
    /// Narrows down the Outfits tab, by `Outfit::own`.
    pub enum OutfitFilter {
        All = "All",
        Saved = "Saved",
        Characters = "Characters",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_parts_go_by_number_or_by_name() {
        use BodyPartFilter::*;
        for (id, name, expected) in [
            (17, "Head", Some(Head)),
            (79, "", Some(Head)),
            (0, "DynamicHead", Some(Head)),
            (27, "Torso", Some(Torso)),
            (28, "Right Arm", Some(RightArm)),
            (28, "", Some(RightArm)),
            (29, "", Some(LeftArm)),
            (0, "Left Arm", Some(LeftArm)),
            (30, "LeftLeg", Some(LeftLeg)),
            (30, "", Some(LeftLeg)),
            (31, "", Some(RightLeg)),
            (0, "Right Leg", Some(RightLeg)),
            (0, "left arm", None),
            (8, "Hat", None),
        ] {
            let kind = ItemKind { id, name: name.to_owned() };
            let fits: Vec<_> = BodyPartFilter::ALL.into_iter().filter(|f| f.matches(&kind)).collect();
            assert_eq!(fits, [Some(All), expected].into_iter().flatten().collect::<Vec<_>>(), "{id} {name:?}");
        }
    }

    #[test]
    fn only_tabs_of_owned_items_ask_the_inventory() {
        use AvatarTab::*;
        let kinds = |tab: AvatarTab| tab.inventory_query().map(|q| q.split(',').collect::<Vec<_>>());
        for tab in AvatarTab::ALL {
            match kinds(tab) {
                None => assert!(matches!(tab, Wearing | Outfits | Body), "{tab:?}"),
                Some(kinds) => {
                    let plain = |k: &&str| !k.is_empty() && k.chars().all(|c| c.is_ascii_alphabetic());
                    assert!(kinds.iter().all(plain), "{tab:?}: {kinds:?}");
                }
            }
        }
        for (tab, count) in [(Accessories, 7), (Layered, 9), (Animations, 7)] {
            assert_eq!(kinds(tab).unwrap().len(), count, "{tab:?}");
        }
        for (tab, expected) in [(Hair, "HairAccessory"), (Shirts, "Shirt"), (Pants, "Pants"), (TShirts, "TShirt")] {
            assert_eq!(tab.inventory_query(), Some(expected));
        }
        assert_eq!(kinds(Faces).unwrap(), ["Face", "DynamicHead"]);
        assert_eq!(
            kinds(BodyParts).unwrap(),
            ["Head", "DynamicHead", "Torso", "LeftArm", "RightArm", "LeftLeg", "RightLeg"]
        );
    }
}
