//! D-876. Opponents' libraries, independent permissions and the owner's loss.
use engine_core::{
    ChoiceKind, Event, GameConfig, OptionDesc, PlayerId, Response,
    testing::Scenario,
    turn::Step,
    zones::Zone::{Battlefield, Exile, Graveyard, Hand, Library},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const ARCHIVE: &str = "Name:Test Gilded Archive\nManaCost:2\nTypes:Artifact\n\
 T:Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | TriggerZones$ Battlefield | Execute$ Browse\n\
 SVar:Browse:DB$ Dig | Defined$ Player.Opponent | DigNum$ 1 | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Lend\n\
 SVar:Lend:DB$ Effect | RememberObjects$ Remembered | StaticAbilities$ Permit | Duration$ Permanent | ForgetOnMoved$ Exile | SubAbility$ Clear\n\
 SVar:Permit:Mode$ Continuous | Affected$ Card.IsRemembered | AffectedZone$ Exile | MayPlay$ True | MayPlayIgnoreColor$ True\n\
 SVar:Clear:DB$ Cleanup | ClearRemembered$ True\n";
const DUE: &str = "T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Permanent.OppOwn+YouCtrl+nonLand | TriggerZones$ Battlefield | Execute$ Pay\n\
 SVar:Pay:DB$ LoseLife | Defined$ TriggeredCardOwner | LifeAmount$ Due\n\
 SVar:Due:TriggeredCard$CardManaCost\nOracle:You may play the archive cards and spend mana as though it were mana of any color on those spells.";
const BIRD: &str =
    "Name:Test Red Glider\nManaCost:R U\nTypes:Creature Bird\nPT:1/2\nK:Flash\nOracle:Flash";
const OWN: &str =
    "Name:Test Grey Glider\nManaCost:0\nTypes:Creature Bird\nPT:1/2\nK:Flash\nOracle:Flash";
const TAKE: &str = "Name:Test Dissension\nManaCost:0\nTypes:Instant\nA:SP$ GainControl | ValidTgts$ Creature\nOracle:Text.";
const REMOVE: &str =
    "Name:Test Rust\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Permanent\nOracle:Text.";

fn brief() -> String {
    ARCHIVE
        .replace("End of Turn", "Upkeep")
        .replace(" | ChangeNum$ All", "")
        .replace(" | Duration$ Permanent", "")
        .replace("Card.IsRemembered", "Card.IsRemembered+nonLand")
        + "Oracle:During this turn you may cast the archive cards and spend mana as though it were mana of any color on those spells."
}
fn scene(text: &str) -> Scenario {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[text, BIRD, OWN, TAKE, REMOVE], &[]),
        876,
    );
    sc.card(A, Battlefield, "Test Gilded Archive");
    sc.cards(A, Battlefield, &["Forest"; 2]);
    for p in [A, B, C] {
        sc.library(p, "Forest", 7);
    }
    sc.card(B, Library, "Test Red Glider");
    sc.card(C, Library, "Mountain");
    sc.card(A, Hand, "Test Grey Glider");
    sc.card(A, Hand, "Test Rust");
    sc.card(C, Hand, "Test Dissension");
    sc
}
fn reach(s: &mut Script, turn: PlayerId, step: Step) {
    for _ in 0..120 {
        if s.st.turn.active == turn && s.st.turn.step == step {
            return;
        }
        match s.kind() {
            ChoiceKind::Priority => s.pass(),
            ChoiceKind::DeclareAttackers | ChoiceKind::DeclareBlockers => {
                s.respond(Response::Pick(vec![]))
            }
            k => panic!("unexpected {k:?}"),
        };
    }
    panic!("did not reach {turn:?}/{step:?}");
}

#[test]
fn cr_608_2h_the_owner_loses_life_even_after_a_control_change_or_departure() {
    for response in [None, Some("Test Rust"), Some("Test Dissension")] {
        let mut sc = scene(&format!("{ARCHIVE}{DUE}"));
        sc.turn(A, Step::PostcombatMain);
        let mut s = Script::new(sc.build());
        s.pass_all().pass_all();
        assert_eq!(s.find(A, Exile, "Forest"), None);
        assert!(s.find(B, Exile, "Test Red Glider").is_some());
        assert!(s.find(C, Exile, "Mountain").is_some());
        assert_eq!(
            s.count(|e| matches!(
                e,
                Event::LookedAtLibrary { .. } | Event::LookedAt { .. } | Event::Shuffled { .. }
            )),
            0
        );
        s.cast("Test Grey Glider").pass_all();
        assert!(s.st.stack.is_empty());
        s.cast("Test Red Glider").pay().pass_all();
        assert_eq!(s.st.stack.len(), 1);
        let bird = s.find(B, Battlefield, "Test Red Glider").unwrap();
        if let Some(spell) = response {
            if spell == "Test Dissension" {
                s.pass().pass();
            }
            s.cast(spell).target_object(bird).pass_all();
        }
        let mut replay = Script::new(load_json(&save_json(&s.st)).unwrap());
        for g in [&mut s, &mut replay] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 40);
            assert_eq!(g.st.player(B).life, 38);
            assert_eq!(g.st.player(C).life, 40);
            if response == Some("Test Rust") {
                assert!(g.find(B, Graveyard, "Test Red Glider").is_some());
            }
        }
        assert_eq!(save_json(&s.st), save_json(&replay.st));
    }
}
#[test]
fn cr_611_2c_a_permanent_permission_survives_its_source_and_includes_lands() {
    let mut sc = scene(&format!("{ARCHIVE}{DUE}"));
    sc.turn(A, Step::PostcombatMain);
    let mut s = Script::new(sc.build());
    s.pass_all().pass_all();
    let land = s.find(C, Exile, "Mountain").unwrap();
    s.cast("Test Rust").target("Test Gilded Archive").pass_all();
    reach(&mut s, A, Step::PrecombatMain);
    s.pick("play exiled land", |_, o| {
        *o == OptionDesc::PlayLand { card: land }
    });
    assert!(s.st.stack.is_empty());
    assert!(s.can_cast("Test Red Glider"));
    assert!(s.find(C, Battlefield, "Mountain").is_some());
}

#[test]
fn cr_611_2a_an_implicit_single_card_exile_from_each_library_grants_casting_until_cleanup() {
    let mut sc = scene(&brief());
    sc.turn(C, Step::End);
    let mut s = Script::new(sc.build());
    s.pass_all();
    assert_eq!(s.st.turn.step, Step::Upkeep);
    s.pass_all();
    assert_eq!(s.st.zones.exile.len(), 2);
    let land = s.find(C, Exile, "Mountain").unwrap();
    assert_eq!(
        s.count(|e| matches!(e, Event::LookedAtLibrary { .. } | Event::LookedAt { .. })),
        0
    );
    s.cast("Test Rust").target("Test Gilded Archive").pass_all();
    reach(&mut s, A, Step::PrecombatMain);
    assert!(s.can_cast("Test Red Glider"));
    assert!(!s.has(|_, o| *o == OptionDesc::PlayLand { card: land }));
    reach(&mut s, B, Step::Upkeep);
    s.pass().pass();
    assert_eq!(s.who(), A);
    assert!(!s.can_cast("Test Red Glider"));
    assert_eq!(s.st.zones.exile.len(), 2);
}

#[test]
fn keep_player_choices_and_unbound_ownership_out_of_the_unconditional_route() {
    assert!(forge_test_blockers(&brief()).is_empty());
    for bad in [
        brief().replace("DigNum$ 1", "DigNum$ 2"),
        brief().replace("DigNum$ 1", "DigNum$ 1 | Optional$ True"),
        brief().replace("DigNum$ 1", "DigNum$ 1 | ChangeValid$ Creature"),
        format!(
            "{ARCHIVE}{}",
            DUE.replace("Destination$ Battlefield", "Destination$ Hand")
        ),
        format!(
            "{ARCHIVE}{}",
            DUE.replace("TriggeredCardOwner", "TriggeredCardOwnerOther")
        ),
        format!(
            "{ARCHIVE}{}",
            DUE.replace(
                "TriggeredCard$CardManaCost",
                "TriggeredCard$CardManaCost/Plus.2"
            )
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
