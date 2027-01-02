// SPDX-FileCopyrightText: 2027 AniRoqp
// SPDX-License-Identifier: LicenseRef-PolyForm-Strict-1.0.0

//! Takes in what the workers, the watcher and the tray have to tell.

use std::time::Instant;

use super::questions::Ask;
use super::workshop::put;
use super::{DxmApp, DEMO};
use crate::shop::Answer;
use crate::types::*;

fn failed<T>(answer: &Outcome<T>) -> Option<&str> {
    answer.as_ref().err().map(String::as_str)
}

/// The question this is the last word on, and what went wrong if it did.
fn answer_to(msg: &Msg) -> Option<(Ask, Option<&str>)> {
    use Msg::*;
    Some(match msg {
        Account(r) => (Ask::Account, failed(r)),
        Charts(rows) => (Ask::Charts, failed(rows)),
        Lists(lists) => {
            let nothing = lists.recent.roblox.is_none() && lists.favs.roblox.is_none();
            (Ask::Lists, nothing.then_some("Roblox sent no lists."))
        }
        Found { games, .. } => (Ask::Search, failed(games)),
        LinkInSearch(found) => (Ask::Search, failed(found)),
        LinkInWindow { found, .. } => (Ask::LinkWindow, failed(found)),

        Facts(facts) => (Ask::Facts(facts.universe), None),
        Passes { universe, passes } => (Ask::Passes(*universe), failed(passes)),
        Servers { universe, servers, .. } => (Ask::Servers(*universe), failed(servers)),
        Voted { universe, done, .. } => (Ask::Vote(*universe), failed(done)),
        Starred { universe, done, .. } => (Ask::Favourite(*universe), failed(done)),
        ClipOf { universe, clip } => (Ask::ClipOf(*universe), clip.is_none().then_some("There is no clip.")),
        ClipReady { clip, video } => (Ask::Clip(*clip), failed(video)),
        PingsDone => (Ask::Pings, None),

        MyProfile(r) => (Ask::MyProfile, failed(r)),
        BioSaved(r) => (Ask::Bio, failed(r)),
        Person { id, profile } => (Ask::Person(*id), failed(profile)),
        Players { piece: Piece::First, found } => (Ask::Players, failed(found)),
        Players { piece: Piece::Next, found } => (Ask::MorePlayers, failed(found)),
        RequestSent { id, done, .. } => (Ask::Befriend(*id), failed(done)),
        RequestAnswered { id, done, .. } => (Ask::Reply(*id), failed(done)),
        People { tab, piece: Piece::First, people } => (Ask::People(*tab), failed(people)),
        People { tab, piece: Piece::Next, people } => (Ask::MorePeople(*tab), failed(people)),

        Look(answer) => (Ask::Look, failed(answer)),
        Figure { figure, .. } => (Ask::Figure, failed(figure)),
        Kits => (Ask::Kits, None),
        Items { tab, items, .. } => (Ask::Items(*tab), failed(items)),
        Outfits { outfits, .. } => (Ask::Outfits, failed(outfits)),
        Item(found) => (Ask::Item, failed(found)),
        OutfitOpened { look, .. } => (Ask::OutfitChange, failed(look)),
        OutfitsChanged(done) => (Ask::OutfitChange, failed(done)),
        LookSaved { refused, .. } => (Ask::SaveLook, failed(refused)),

        Shop(answer) => match answer {
            Answer::Departments(r) => (Ask::Departments, failed(r)),
            Answer::Store(r) => (Ask::Store, failed(r)),
            Answer::Pictures(more, r) => (if *more { Ask::MoreShop } else { Ask::Shop }, failed(r)),
            Answer::Similar(_, r) => (Ask::ShopItem, failed(r)),
            Answer::Figure(r) => (Ask::Fitting, failed(r)),
            Answer::Recommended(r) => (Ask::Recommended, failed(r)),
            Answer::Styles(more, r) => (if *more { Ask::MoreStyles } else { Ask::Styles }, failed(r)),
            Answer::StyleInside(_, r) => (Ask::StyleInside, failed(r)),
            Answer::Suggestions(r) => (Ask::Suggestions, failed(r)),
            Answer::Checked(r) => (Ask::Checkout, failed(r)),
            Answer::Favorited(key, _, r) => (Ask::Mark(*key), failed(r)),
            Answer::Found(..) | Answer::Item(_) | Answer::Flat(_) | Answer::StyleList(_) => return None,
        },

        Launched(r) => (Ask::Launch, failed(r)),
        PlaceKnown { place, found } => {
            let complete = found.as_ref().is_some_and(|(_, icon)| icon.is_some());
            (Ask::Place(*place), (!complete).then_some("Roblox doesn't know it."))
        }
        StudioCreations(_, r) => (Ask::Studio, failed(r)),
        RobuxPacks(r) => (Ask::Packs, failed(r)),
        RobuxRates(r) => (Ask::Rates, failed(r)),
        StoresRead(r) => (Ask::Stores, failed(r)),
        PlaceFileChosen(_) | WallpaperChosen(_) | BlockPicture { .. } => (Ask::Dialog, None),
        Wallpaper { picture, .. } => (Ask::Wallpaper, failed(picture)),
        RobloxChecked { newer, .. } => (Ask::RobloxUpdate, failed(newer)),
        AppChecked { newer, .. } => (Ask::AppUpdate, failed(newer)),
        PatchLoaded { program, .. } => (Ask::Patch, failed(program)),

        // Pictures end their own questions, one for each game. The rest answers nothing, or is
        // followed by something that does.
        Pictures(_) | ForAccount(..) | LoginCode { .. } | CodeTyped { .. } | SignedIn(_) | SignedOut(_)
        | FirstCharts(_) | RecentGame(_) | Details(_) | Ping { .. } | Located { .. } | LocatingDone { .. }
        | Nearest { .. } | FlatPictures(_) | ThisPc { .. } | Plays(_) | RobloxClosed | PlayerStays { .. }
        | PlayerEnded { .. } | StudioLocal(..) | StudioNewest(_) | StudioOpened(_) | StudioRunning(_) | Tray(_) => return None,
    })
}

impl DxmApp {
    /// For one message from `Workers::next`, which has thrown away what belongs to an old account.
    pub(super) fn take_in(&mut self, msg: Msg) {
        use Msg::*;
        if let Some((what, error)) = answer_to(&msg) {
            self.asked.end(what, Instant::now(), error);
        }
        match msg {
            ForAccount(_, msg) => self.take_in(*msg),

            LoginCode { code, picture } => self.login_code(code, picture),
            CodeTyped { code, by } => self.code_typed(&code, by),
            SignedIn(answer) => self.signed_in(answer),
            Account(answer) => self.take_in_account(answer),
            SignedOut(answer) => self.signed_out_everywhere(answer),

            FirstCharts(rows) => {
                if !matches!(self.sorts, Some(Ok(_))) {
                    self.take_in_charts(Ok(rows));
                }
            }
            Charts(answer) => {
                self.take_in_charts(answer);
                if DEMO {
                    self.fill_demo_lists();
                }
            }
            Found { words, games } => self.take_in_search(&words, games),
            Lists(lists) => self.join_lists(lists),
            RecentGame(game) => self.add_recent(game),
            Pictures(found) => self.take_in_thumbs(found),
            LinkInSearch(found) => self.take_in_lookup(found),
            LinkInWindow { wanted, found } => self.link_found(wanted, found),

            Details(game) => game.into_iter().for_each(|game| self.take_in_details(game)),
            Facts(facts) => self.take_in_facts(*facts),
            // What is known already is better than an error.
            Passes { universe, passes: Ok(passes) } if universe == self.shown_game => self.game_passes = Some(passes),
            Servers { universe, piece, servers: Ok(servers) } if universe == self.shown_game => {
                self.take_in_servers(piece, servers);
            }
            Passes { .. } | Servers { .. } => {}
            Voted { universe, vote, done } => self.take_in_vote(universe, vote, done),
            Starred { universe, on, done } => self.take_in_fav(universe, on, done),
            ClipOf { universe, clip } => self.previews.learn(universe, clip),
            ClipReady { clip, video } => self.take_in_clip(clip, video),

            Ping { site, ping } => self.take_in_ping(site, ping),
            PingsDone => {}
            Located { job, at } => self.take_in_place(job, at),
            LocatingDone { search, note } => self.locating_done(search, note),
            Nearest { search, place, found } => self.nearest_found(search, place, found),

            MyProfile(answer) => answer.into_iter().for_each(|profile| self.take_in_my_profile(profile)),
            BioSaved(answer) => self.bio_saved(answer),
            Person { id, profile } => profile.into_iter().for_each(|profile| self.take_in_person(id, profile)),
            Players { piece, found } => self.take_in_players(piece, found),
            RequestSent { id, name, done } => self.request_sent(id, &name, done),
            RequestAnswered { id, name, accepted, done } => self.request_answered(id, &name, accepted, done),
            People { tab, piece, people } => self.take_in_people(tab, piece, people),

            Look(answer) => self.take_in_look(answer),
            FlatPictures(addresses) => self.take_in_flat_pictures(addresses),
            Figure { of, figure } => self.take_in_figure(of, figure),
            Kits => {
                [&mut self.stage, &mut self.shop.stage].into_iter().for_each(|stage| stage.look_again());
                if let Some(pause) = crate::avatar_3d::next_try() {
                    self.ctx.request_repaint_after(pause);
                }
            }
            Items { tab, piece, items } => items.into_iter().for_each(|items| self.take_in_items(tab, piece, items)),
            Outfits { piece, outfits } => outfits.into_iter().for_each(|outfits| self.take_in_outfits(piece, outfits)),
            Item(found) => self.item_found(found),
            OutfitOpened { name, look } => self.wear_opened_outfit(&name, look),
            OutfitsChanged(answer) => self.outfits_changed(answer),
            LookSaved { sent, refused } => self.avatar_saved(*sent, refused),

            Shop(answer) => self.shop_answers(answer),

            ThisPc { player, handler, startup, studio } => {
                self.player_path = player;
                self.handler = handler;
                self.workshop.installed = studio;
                // Task Manager can switch it off, too.
                if self.settings.startup.with_windows != startup {
                    self.settings.startup.with_windows = startup;
                    self.save_settings();
                }
                self.sync_tray_state();
                self.check_updates(false);
            }
            Launched(answer) => self.launch_done(answer),
            Plays(place) => self.game_runs(place),
            RobloxClosed => self.roblox_closed(),
            PlayerStays { pid } => self.player_stays(pid),
            PlayerEnded { pid } => self.player_ended(pid),
            PlaceKnown { place, found } => self.place_found(place, found),

            StudioLocal(id, local) if self.my_id() == Some(id) => self.take_in_studio(local),
            StudioCreations(id, found) if self.my_id() == Some(id) => self.take_in_creations(found),
            StudioLocal(..) | StudioCreations(..) => {}
            StudioNewest(found) => put(&mut self.workshop.newest, found),
            StudioOpened(answer) => self.studio_opened(answer),
            StudioRunning(count) => self.studios_run(count),

            RobuxPacks(packs) => put(&mut self.shelf.packs, packs),
            RobuxRates(rates) => put(&mut self.shelf.rates, rates),
            StoresRead(answer) => self.stores_read(answer),

            PlaceFileChosen(path) => {
                if let Some(path) = path {
                    self.do_action(Action::OpenInStudio(crate::studio::Target::File(path.into())));
                }
            }
            WallpaperChosen(path) => path.into_iter().for_each(|path| self.use_wallpaper(path)),
            Wallpaper { path, picture } => self.take_in_wallpaper(path, picture),
            BlockPicture { block, path } => self.use_block_picture(block, path),

            Tray(pick) => self.tray_wants(pick),
            RobloxChecked { asked, newer } => self.roblox_checked(asked, newer),
            AppChecked { asked, newer } => self.app_checked(asked, newer),
            PatchLoaded { version, program } => self.patch_loaded(version, program),
        }
        self.show_marks();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_ends_its_question() {
        let mut app = DxmApp::for_tests();
        let now = Instant::now();
        app.asked.begin(Ask::MyProfile, now);
        app.asked.begin(Ask::MorePeople(SocialTab::Followers), now);
        app.show_marks();
        assert!(app.my_profile_loading && app.social_loading_more.contains(&SocialTab::Followers));
        app.take_in(Msg::MyProfile(Err("No answer.".into())));
        app.take_in(Msg::People { tab: SocialTab::Followers, piece: Piece::Next, people: Ok(Batch::default()) });
        assert!(!app.my_profile_loading && app.social_loading_more.is_empty());
        assert_eq!(app.my_profile_err.as_deref(), Some("No answer."));
    }

    #[test]
    fn what_windows_says_about_starting_with_it_counts() {
        let mut app = DxmApp::for_tests();
        app.settings.startup.with_windows = true;
        let found = || Msg::ThisPc { player: None, handler: "DXMproject".into(), startup: false, studio: true };
        assert_eq!(app.questions(|app| app.take_in(found())), 1, "one look for a newer Roblox");
        assert!(!app.settings.startup.with_windows && app.workshop.installed);
        assert_eq!(app.handler, "DXMproject");
    }

    #[test]
    fn studio_answers_are_for_the_person_who_asked() {
        let mut app = DxmApp::for_tests();
        app.take_in(Msg::StudioCreations(2, Err("No answer.".into())));
        assert!(app.workshop.creations.is_none());
        app.take_in(Msg::StudioCreations(1, Err("No answer.".into())));
        assert!(matches!(app.workshop.creations, Some(Err(_))));
    }
}
