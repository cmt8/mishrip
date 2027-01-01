//! D-811. See docs/rules-notes/d811-opponent-choices.md.
use card_model::{Keyword, describe::rules_text};
use engine_core::{
    ChoiceKind, Event, GameConfig, ObjectId, OptionDesc, PlayerId,
    client::{EventView, Seat},
    layers::chars,
    seat_view,
    testing::Scenario,
    turn::Step,
    zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const D: PlayerId = PlayerId(3);
const OFFER: &str = "Test Road Signs";
const SPLIT: &str = "Test Sealed Wagers";
const PARTY: &str = "Test Trail Guide";
const SWIFT: &str = "Test Shy Bird";
const PUBLIC: &str = "Name:Test Road Signs\nManaCost:0\nTypes:Instant\n\
 A:SP$ GenericChoice | Choices$ First,Second | Defined$ Opponent | TempRemember$ Chooser | ShowChoice$ True | SubAbility$ Borrow | SpellDescription$ Text.\n\
 SVar:First:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ Roam | SpellDescription$ Roam\n\
 SVar:Second:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ Rest | SpellDescription$ Rest\n\
 SVar:Borrow:DB$ RepeatEach | RepeatPlayers$ Player.NotedForRoam | RepeatSubAbility$ Take | SubAbility$ Share | ClearRememberedBeforeLoop$ True\n\
 SVar:Take:DB$ GainControl | Choices$ Creature.RememberedPlayerCtrl | LoseControl$ EOT | Untap$ True | AddKWs$ Haste\n\
 SVar:Share:DB$ RepeatEach | RepeatPlayers$ Player.NotedForRest | RepeatSubAbility$ Learn | ClearRememberedBeforeLoop$ True\n\
 SVar:Learn:DB$ Draw | SubAbility$ Make\nSVar:Make:DB$ Token | TokenScript$ test_bee\nOracle:Text.";
const PRIVATE: &str = "Name:Test Sealed Wagers\nManaCost:0\nTypes:Sorcery\n\
 A:SP$ GenericChoice | Choices$ Bell,Horn | Defined$ Opponent | TempRemember$ Chooser | Secretly$ True | SubAbility$ Bells | SpellDescription$ Text.\n\
 SVar:Bell:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ Ring | SpellDescription$ Ring\n\
 SVar:Horn:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ Blow | SpellDescription$ Blow\n\
 SVar:Bells:DB$ Branch | BranchConditionSVar$ PlayerCountOpponents$HasPropertyNotedForRing | BranchConditionSVarCompare$ EQPlayerCountOpponents$Amount | TrueSubAbility$ Low | FalseSubAbility$ Horns\n\
 SVar:Horns:DB$ Branch | BranchConditionSVar$ PlayerCountOpponents$HasPropertyNotedForBlow | BranchConditionSVarCompare$ EQPlayerCountOpponents$Amount | TrueSubAbility$ Mid | FalseSubAbility$ High\n\
 SVar:Low:DB$ DealDamage | Defined$ Opponent | NumDmg$ 1 | SubAbility$ Clear\n\
 SVar:Mid:DB$ DealDamage | Defined$ Opponent | NumDmg$ 3 | SubAbility$ Clear\n\
 SVar:High:DB$ DealDamage | Defined$ Opponent.NotedForRing | NumDmg$ 5 | SubAbility$ Clear\n\
 SVar:Clear:DB$ Pump | Defined$ Player | ClearNotedCardsFor$ Ring,Blow\nOracle:Text.";
const SHARED: &str = "Name:Test Trail Guide\nManaCost:0\nTypes:Creature Elf\nPT:1/2\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Ask | TriggerDescription$ Text.\n\
 SVar:Ask:DB$ GenericChoice | Choices$ Swarm,Vase,Page | Defined$ Opponent | TempRemember$ Chooser | ShowChoice$ ExceptSelf | SubAbility$ One\n\
 SVar:Swarm:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ Buzz | SpellDescription$ Buzz\n\
 SVar:Vase:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ Pot | SpellDescription$ Pot\n\
 SVar:Page:DB$ Pump | Defined$ Remembered | NoteCards$ Self | NoteCardsFor$ See | SpellDescription$ See\n\
 SVar:One:DB$ RepeatEach | RepeatPlayers$ Player.NotedForBuzz | RepeatSubAbility$ Us | SubAbility$ Two | ClearRememberedBeforeLoop$ True\n\
 SVar:Us:DB$ Pump | RememberObjects$ You | SubAbility$ Bees\n\
 SVar:Bees:DB$ Token | TokenOwner$ Remembered | TokenScript$ test_bee\n\
 SVar:Two:DB$ RepeatEach | RepeatPlayers$ Player.NotedForPot | RepeatSubAbility$ Them | SubAbility$ Three | ClearRememberedBeforeLoop$ True\n\
 SVar:Them:DB$ Pump | RememberObjects$ You | SubAbility$ Jar\n\
 SVar:Jar:DB$ Token | TokenOwner$ Remembered | TokenScript$ test_jar\n\
 SVar:Three:DB$ RepeatEach | RepeatPlayers$ Player.NotedForSee | RepeatSubAbility$ Read | SubAbility$ Done | ClearRememberedBeforeLoop$ True\n\
 SVar:Read:DB$ Pump | RememberObjects$ You | SubAbility$ Learn\n\
 SVar:Learn:DB$ Draw | Defined$ Remembered\n\
 SVar:Done:DB$ Pump | Defined$ Player | ClearNotedCardsFor$ Buzz,Pot,See\nOracle:Text.";
const TOKENS: [(&str, &str); 2] = [
    (
        "test_bee",
        "Name:Test Wild Bee\nManaCost:no cost\nTypes:Creature Insect\nColors:green\nPT:1/1\nOracle:",
    ),
    (
        "test_jar",
        "Name:Test Jar\nManaCost:no cost\nTypes:Artifact\nOracle:",
    ),
];
fn scene() -> Scenario {
    let bird =
        "Name:Test Shy Bird\nManaCost:U\nTypes:Creature Bird\nPT:1/1\nK:Shroud\nOracle:Shroud";
    let double = "Name:Test Twin Hive\nManaCost:1\nTypes:Enchantment\n\
 R:Event$ CreateToken | ActiveZones$ Battlefield | ValidToken$ Card.YouCtrl | EffectOnly$ True | ReplaceWith$ More | Description$ Text.\n\
 SVar:More:DB$ ReplaceToken | Type$ Amount\nOracle:Text.";
    let mut sc = Scenario::new(
        GameConfig::commander(4),
        forge_test_catalog(&[PUBLIC, PRIVATE, SHARED, bird, double], &TOKENS),
        811,
    );
    for p in [A, B, C, D] {
        sc.library(p, "Forest", 8);
    }
    sc.turn(B, Step::PrecombatMain);
    sc.cards(B, Hand, &[OFFER, SPLIT, PARTY]);
    sc
}
fn choose(s: &mut Script, p: PlayerId, word: &str) {
    assert_eq!(s.who(), p);
    assert!(matches!(s.kind(), ChoiceKind::ChooseOne { .. }));
    s.pick(
        word,
        |_, o| matches!(o,OptionDesc::Instruction{text,..} if text==word),
    );
}
fn tokens(s: &Script, p: PlayerId, name: &str) -> usize {
    s.st.zones
        .battlefield
        .iter()
        .filter(|&&id| {
            let o = s.st.object(id);
            o.owner == p && o.controller == p && o.is_token && s.name(id) == name
        })
        .count()
}
fn has(s: &Script, id: ObjectId) -> bool {
    s.has(|_, o| matches!(o,OptionDesc::Card{card} if *card==id))
}
fn borrow(s: &mut Script, id: ObjectId) {
    assert_eq!((s.who(), s.kind()), (B, ChoiceKind::ChooseCards));
    s.pick(
        "creature",
        |_, o| matches!(o,OptionDesc::Card{card} if *card==id),
    );
}
#[test]
fn cr_101_4_public_answers_precede_the_controllers_untargeted_choice() {
    let mut sc = scene();
    sc.turn(C, Step::End);
    let first = sc.card(A, Battlefield, SWIFT);
    let second = sc.card(C, Battlefield, SWIFT);
    let unpicked = sc.card(C, Battlefield, SWIFT);
    let other = sc.card(D, Battlefield, SWIFT);
    for id in [first, second, unpicked, other] {
        sc.tapped(id);
    }
    let mut s = Script::new(sc.build());
    let spell = s.find(B, Hand, OFFER).unwrap();
    let text = rules_text(s.st.card_def(spell)).join(" ");
    assert!(
        text.contains("each opponent chooses roam or rest")
            || text.contains("Each opponent chooses roam or rest"),
        "{text}"
    );
    s.pass().pass().pass().cast(OFFER).pay().pass_all();
    choose(&mut s, C, "Roam");
    assert_eq!(
        s.count(|e| matches!(
            e,
            Event::InstructionChosen {
                player: C,
                index: 0,
                ..
            }
        )),
        1
    );
    choose(&mut s, D, "Rest");
    assert_eq!(s.st.player(B).drawn_this_turn, 0);
    choose(&mut s, A, "Roam");
    assert!(has(&s, first) && has(&s, second) && has(&s, unpicked) && !has(&s, other));
    borrow(&mut s, second);
    assert!(has(&s, first) && !has(&s, unpicked));
    assert_eq!(chars(&s.st, second).controller, C);
    assert!(s.st.object(second).tapped);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        borrow(g, first);
        for id in [first, second] {
            assert_eq!(chars(&g.st, id).controller, B);
            assert!(chars(&g.st, id).has(Keyword::Haste));
            assert!(!g.st.object(id).tapped);
        }
        assert!(g.st.object(unpicked).tapped && g.st.object(other).tapped);
        assert_eq!(tokens(g, B, "Test Wild Bee"), 1);
        assert_eq!(g.st.player(B).drawn_this_turn, 1);
        g.pass_all();
        assert_eq!(chars(&g.st, first).controller, A);
        assert_eq!(chars(&g.st, second).controller, C);
        assert!(!chars(&g.st, second).has(Keyword::Haste));
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}
#[test]
fn can_choose_a_word_with_no_creature_and_other_rewards_still_use_replacements() {
    let mut sc = scene();
    sc.card(B, Battlefield, "Test Twin Hive");
    let mut s = Script::new(sc.build());
    s.cast(OFFER).pass_all();
    choose(&mut s, C, "Rest");
    choose(&mut s, D, "Roam");
    choose(&mut s, A, "Rest");
    assert_eq!(tokens(&s, B, "Test Wild Bee"), 4);
    assert_eq!(s.st.player(B).drawn_this_turn, 2);
    assert_eq!(s.count(|e| matches!(e, Event::Replaced { .. })), 1);
}
#[test]
fn a_trigger_shares_each_token_and_draw_with_its_chooser() {
    let mut s = Script::new(scene().build());
    s.cast(PARTY).pass_all().pass_all();
    choose(&mut s, C, "See");
    choose(&mut s, D, "Pot");
    assert_eq!(tokens(&s, D, "Test Jar"), 0);
    choose(&mut s, A, "Buzz");
    for p in [A, B, C, D] {
        assert_eq!(tokens(&s, p, "Test Jar"), usize::from(p == B || p == D));
        assert_eq!(
            tokens(&s, p, "Test Wild Bee"),
            usize::from(p == B || p == A)
        );
        assert_eq!(s.st.player(p).drawn_this_turn, u32::from(p == B || p == C));
    }
}
#[test]
fn repeated_shared_rewards_group_tokens_and_draws_in_apnap_order() {
    for answer in ["See", "Buzz"] {
        let mut s = Script::new(scene().build());
        s.cast(PARTY).pass_all().pass_all();
        choose(&mut s, C, answer);
        choose(&mut s, D, "Pot");
        choose(&mut s, A, answer);
        if answer == "See" {
            let drawn: Vec<_> = s
                .events
                .iter()
                .filter_map(|e| match e {
                    Event::Drew { player, .. } => Some(*player),
                    _ => None,
                })
                .collect();
            assert_eq!(drawn, [B, B, C, A]);
        } else {
            assert_eq!(tokens(&s, B, "Test Wild Bee"), 2);
            assert_eq!(tokens(&s, C, "Test Wild Bee"), 1);
            assert_eq!(tokens(&s, D, "Test Wild Bee"), 0);
            assert_eq!(tokens(&s, A, "Test Wild Bee"), 1);
        }
    }
}
#[test]
fn secret_answers_are_private_then_revealed_before_damage() {
    let st = scene().build();
    let mut left = Script::new(st.clone());
    let mut right = Script::new(st.clone());
    for (s, word) in [(&mut left, "Ring"), (&mut right, "Blow")] {
        s.cast(SPLIT).pass_all();
        choose(s, C, word);
        choose(s, D, "Ring");
        assert_eq!(s.count(|e| matches!(e, Event::InstructionChosen { .. })), 0);
    }
    for seat in [Seat::Spectator, Seat::Player(A), Seat::Player(D)] {
        assert_eq!(seat_view(&left.st, seat), seat_view(&right.st, seat));
        assert_eq!(
            EventView::new(&st, seat).redact(&left.events),
            EventView::new(&st, seat).redact(&right.events)
        );
    }
    let mut saved = Script::new(load_json(&save_json(&right.st)).unwrap());
    for g in [&mut right, &mut saved] {
        choose(g, A, "Ring");
        for p in [A, B, C, D] {
            assert_eq!(g.st.player(p).life, if p == C || p == B { 40 } else { 35 });
        }
        let announcements: Vec<_> = g
            .events
            .iter()
            .take_while(|e| !matches!(e, Event::DamageDealt { .. }))
            .filter_map(|e| match e {
                Event::InstructionChosen { player, index, .. } => Some((*player, *index)),
                _ => None,
            })
            .collect();
        assert_eq!(announcements, [(C, 1), (D, 0), (A, 0)]);
    }
    assert_eq!(saved.st.state_hash(), right.st.state_hash());
}
#[test]
fn both_unanimous_branches_hit_only_opponents() {
    for (word, life) in [("Ring", 39), ("Blow", 37)] {
        let mut s = Script::new(scene().build());
        s.cast(SPLIT).pass_all();
        for p in [C, D, A] {
            choose(&mut s, p, word);
        }
        assert_eq!(s.st.player(B).life, 40);
        for p in [A, C, D] {
            assert_eq!(s.st.player(p).life, life);
        }
    }
}
#[test]
fn reject_mismatched_words_rewards_and_partial_conditions() {
    for bad in [
        PUBLIC.replace("Player.NotedForRoam", "Player.NotedForRest"),
        PUBLIC.replace("Untap$ True", "Untap$ False"),
        PUBLIC.replace("AddKWs$ Haste", "AddKWs$ Vigilance"),
        PUBLIC.replace("Draw | SubAbility", "Draw | NumCards$ 2 | SubAbility"),
        SHARED.replace("TokenOwner$ Remembered", "TokenOwner$ You"),
        SHARED.replace("Buzz,Pot,See", "Buzz,See"),
        PRIVATE.replace("EQPlayerCount", "LEPlayerCount"),
        PRIVATE.replace("Opponent.NotedForRing", "Opponent.NotedForBlow"),
        PRIVATE.replace("Secretly$ True", "Secretly$ False"),
        PRIVATE.replace("NumDmg$ 3", "NumDmg$ 0"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
