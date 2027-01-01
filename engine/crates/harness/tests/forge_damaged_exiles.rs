//! D-1204. See docs/rules-notes/d1204-damaged-exiles.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response, events::Until, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Night Bell";
const SOURCE: &str = "Test Woodland Hermit";
const STUDY: &str = "Test Summer Study";
const TRICK: &str = "Test Summer Trick";

const BELL: &str = "Name:Test Night Bell\nManaCost:4\nTypes:Artifact\n\
 T:Mode$ DamageAll | ValidSource$ Elf.YouCtrl+inZoneBattlefield | ValidTarget$ Opponent | TriggerZones$ Battlefield | Execute$ Open | TriggerDescription$ Text.\n\
 SVar:Open:DB$ Dig | Defined$ TriggeredTargets | DigNum$ 1 | DestinationZone$ Exile | ChangeNum$ All | RememberChanged$ True | SubAbility$ Permit\n\
 SVar:Permit:DB$ Effect | EffectOwner$ You | RememberObjects$ Remembered | StaticAbilities$ Offer | SubAbility$ Clear | ForgetOnMoved$ Exile\n\
 SVar:Offer:Mode$ Continuous | AffectedZone$ Exile | Affected$ Card.IsRemembered | MayPlayIgnoreType$ True | MayPlay$ True\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n\
 Oracle:You can play those cards this turn. For the spells you may spend mana as though it were mana of any color.";
const ELF: &str = "Name:Test Woodland Hermit\nManaCost:3\nTypes:Creature Elf\nPT:2/1\nA:AB$ DamageAll | Cost$ Sac<1/CARDNAME> | ValidPlayers$ Player | NumDmg$ 3 | SpellDescription$ Text.\nOracle:Text.";
const WOLF: &str = "Name:Test Woodland Pup\nManaCost:2\nTypes:Creature Wolf\nPT:1/2\nOracle:";
const BLUE: &str = "Name:Test Summer Study\nManaCost:U\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 5\nOracle:Text.";
const CLEAR: &str = "Name:Test Summer Trick\nManaCost:C\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2\nOracle:Text.";
const STOP: &str = "Name:Test Summer Guard\nManaCost:0\nTypes:Instant\nA:SP$ PreventDamage | ValidTgts$ Any | Amount$ 3\nOracle:Text.";
const BREAK: &str = "Name:Test Summer Gust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Artifact\nOracle:Text.";
const DRAW: &str = "Name:Test Summer Moon\nManaCost:0\nTypes:Instant\nA:SP$ Draw\nOracle:Text.";

fn scene() -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[BELL, ELF, WOLF, BLUE, CLEAR, STOP, BREAK, DRAW], &[]),
        1204,
    );
    sc.turn(A, Step::PostcombatMain);
    sc.library(A, "Forest", 8);
    sc.cards(A, Battlefield, &[NAME, SOURCE, "Forest"]);
    sc
}

#[test]
fn cr_609_4b_the_grant_extends_to_blue_spells_but_does_not_pay_colorless() {
    let mut sc = scene();
    sc.card(B, Library, STUDY);
    sc.card(C, Library, TRICK);
    sc.card(A, Hand, "Test Summer Gust");
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(s.find(A, Battlefield, NAME).unwrap())).join(" ");
    assert!(
        text.contains("Elves you control")
            && text.contains("each of those opponents")
            && text.contains("any color")
            && text.contains("this turn"),
        "{text}"
    );
    s.activate(SOURCE).pay().pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.cast("Test Summer Gust").target(NAME).pass_all();
    let mut restored = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut restored] {
        g.pass_all();
        assert_eq!(g.st.zones.exile.len(), 2);
        assert_eq!(g.count(|e|matches!(e,Event::MayPlay{player:A,cards,until:Until::EndOfTurn,..}if cards.len()==2)),1);
        assert!(g.can_cast(STUDY) && !g.can_cast(TRICK));
        g.cast(STUDY).pay().pass_all();
        assert_eq!(g.st.player(A).life, 42);
        assert!(g.find(B, Graveyard, STUDY).is_some());
    }
    assert_eq!(s.st.state_hash(), restored.st.state_hash());
}

#[test]
fn cr_120_9_one_per_opponent_ignores_other_sources_in_the_same_combat_step() {
    let mut sc = scene();
    sc.turn(A, Step::BeginningOfCombat);
    let ids = sc.cards(A, Battlefield, &[SOURCE, SOURCE, "Test Woodland Pup"]);
    sc.cards(B, Library, &[TRICK, STUDY]);
    sc.card(C, Library, TRICK);
    let mut s = Script::new(sc.build());
    s.pass_all();

    for _ in 0..16 {
        if !s.st.stack.is_empty() {
            break;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass_all(),
            ChoiceKind::DeclareAttackers => {
                let picks = ids
                    .iter()
                    .copied()
                    .zip([B, B, C])
                    .filter_map(|(attacker, defender)| {
                        s.options()
                            .iter()
                            .position(|o| *o == OptionDesc::Attack { attacker, defender })
                    })
                    .collect();
                s.respond(Response::Pick(picks))
            }
            ChoiceKind::DeclareBlockers => s.respond(Response::Pick(vec![])),
            _ => panic!("{:?}", s.decision()),
        };
    }
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 1);
    assert!(s.find(B, Exile, STUDY).is_some());
    assert!(s.find(C, Library, TRICK).is_some());
}

#[test]
fn cr_305_1_check_damage_before_resolution_and_the_library_top_on_resolution() {
    let mut sc = scene();
    sc.card(A, Hand, "Test Summer Guard");
    sc.card(C, Hand, "Test Summer Moon");
    sc.card(B, Library, STUDY);
    sc.cards(C, Library, &["Forest", TRICK]);
    let mut s = Script::new(sc.build());
    s.cast("Test Summer Guard").target_player(B).pass_all();
    s.activate(SOURCE).pay().pass_all();
    s.pass()
        .pass()
        .cast("Test Summer Moon")
        .pass_all()
        .pass_all();
    assert!(s.find(C, Hand, TRICK).is_some());
    assert!(s.find(B, Library, STUDY).is_some());
    let id = s.find(C, Exile, "Forest").unwrap();
    s.pick(
        "foreign land",
        |_, o| matches!(o,OptionDesc::PlayLand{card}if *card==id),
    );
    let land = s.find(C, Battlefield, "Forest").unwrap();
    assert_eq!(chars(&s.st, land).controller, A);
    assert_eq!(s.st.player(A).lands_played_this_turn, 1);
}

#[test]
fn cr_800_4a_skip_eliminated_players_or_empty_libraries_and_expire_at_cleanup() {
    for lost in [false, true] {
        let mut sc = scene();
        if lost {
            sc.life(B, 3);
            sc.card(B, Library, TRICK);
        }
        sc.cards(C, Library, &["Forest", STUDY]);
        let mut s = Script::new(sc.build());
        s.activate(SOURCE).pay().pass_all().pass_all();
        assert!(s.can_cast(STUDY));
        assert_eq!(s.st.zones.exile.len(), 1);
        for _ in 0..18 {
            if s.st.turn.active != A && s.who() == A {
                break;
            }
            s.pass();
        }
        assert_ne!(s.st.turn.active, A);
        assert_eq!(s.who(), A);
        assert!(!s.can_cast(STUDY));
        assert!(s.find(C, Exile, STUDY).is_some());
    }
}

#[test]
fn reject_unbound_groups_and_other_grants() {
    for bad in [
        BELL.replace("ValidTarget$ Opponent", "ValidTarget$ Player"),
        BELL.replace("EffectOwner$ You", "EffectOwner$ Opponent"),
        BELL.replace("DigNum$ 1", "DigNum$ 2"),
        BELL.replace("any color", "any type"),
        BELL.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        BELL.replace("MayPlayIgnoreType$ True", "MayPlayIgnoreType$ False"),
        BELL.replace("TriggeredTargets", "TriggeringPlayer"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
