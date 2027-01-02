// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Everything DXMproject asks Roblox's web services, and the few changes a player can make there.
//!
//! Each part keeps asking and reading apart: a `Call` says what is asked, and a plain function
//! turns the JSON into the program's own types. Reading is lenient, so a missing field or one bad
//! entry never spoils the rest.
//!
//! Every function that fetches blocks its thread. Call them from a worker.

mod avatar;
mod game_page;
mod games;
mod home;
mod http;
mod links;
mod people;
mod pictures;
mod profile;
mod quick_login;
mod session;
mod shop;
mod tabs;
mod text;
mod version;

pub use avatar::{
    add_catalogue_details, kind_by_name, look_and_skin_tones, outfits_of, owned_items,
};
pub use game_page::{clip_of, game_facts, load_clip, send_favourite, send_vote, PREVIEW_WIDTH};
pub use games::{game_and_icon_at, games_by_places, games_by_universe, remember_place_universe, search_games};
pub use home::{saved_lists, fetch_sorts};
pub use http::{both, par_map, signed_out, Call, SITE, WEB};
pub use links::{follow_link, parse_game_link, GameLink, LinkTo};
pub use people::{
    answer_friend_request, ask_to_be_friends, enrich_users, find_players, followed_by, followers_of, friend_requests,
    friends_of, players_by_ids,
};
pub use pictures::{fetch_asset_thumbs, fetch_user_renders, icon_covers, wide_covers, THUMB_BATCH};
pub use profile::{profile_of, save_bio};
pub use quick_login::sign_in_with_code;
pub use session::account_behind;
pub use shop::{
    check_items, fetch_departments, fetch_recommended, fetch_shop_item, fetch_shop_pictures, fetch_similar, fetch_store,
    fetch_style_inside, fetch_style_list, fetch_styles, mark_favorite, search_shop, suggest_words, STYLES_AT_ONCE,
};
pub use tabs::{passes_of, servers_of};
pub use text::{enc, format_commas, new_session_id, str_of};
pub use version::{newer_roblox, other_build, RobloxBuild};
