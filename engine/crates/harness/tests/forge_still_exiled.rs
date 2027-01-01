//! D-614. See docs/rules-notes/d614-still-exiled.md.
use card_model::describe::rules_text;
use engine_core::{
    GameConfig, PlayerId,
    actions::move_object,
    player_view,
    testing::Scenario,
    turn::Step,
    zones::{LibraryPosition, Zone::*},
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};
const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const C: PlayerId = PlayerId(2);
const NAME: &str = "Test Ember Nest";
const NEST: &str = "Name:Test Ember Nest\nManaCost:0\nTypes:Creature Bird\nPT:4/4\n\
 T:Mode$ ChangesZone | Origin$ Any | Destination$ Battlefield | ValidCard$ Card.Self | Execute$ Look | TriggerDescription$ Text.\n\
 SVar:Look:DB$ Dig | Defined$ You | DigNum$ X | ChangeNum$ All | DestinationZone$ Exile | RememberChanged$ True | SubAbility$ Grant\n\
 SVar:Grant:DB$ Effect | StaticAbilities$ Play | RememberObjects$ RememberedCard | Duration$ UntilYourNextEndStep | ForgetOnMoved$ Exile | SubAbility$ Later\n\
 SVar:Play:Mode$ Continuous | MayPlay$ True | Affected$ Card.IsRemembered | AffectedZone$ Exile | Description$ Text.\n\
 SVar:Later:DB$ DelayedTrigger | Mode$ Phase | Phase$ End of Turn | ValidPlayer$ You | RememberObjects$ Remembered | Execute$ Hit | SubAbility$ Done | TriggerDescription$ Text.\n\
 SVar:Hit:DB$ DamageAll | ValidPlayers$ Player.Opponent | NumDmg$ Y\n\
 SVar:Done:DB$ Cleanup | ClearRemembered$ True\n\
 SVar:X:Count$Valid Permanent.Creature+YouCtrl+powerGE4\n\
 SVar:Y:Count$ValidExile Card.IsTriggerRemembered/Twice\n\
 Oracle:When Test Ember Nest enters, exile the top X cards of your library, where X is the number of creatures you control with power 4 or greater. You may play those cards until your next end step. At the beginning of your next end step, Test Ember Nest deals 2 damage to each opponent for each of those cards that are still exiled.";
const SPELL: &str = "Name:Test Quick Exit\nManaCost:0\nTypes:Instant\nA:SP$ GainLife | LifeAmount$ 2 | SpellDescription$ Text.\nOracle:You gain 2 life.";
const QUICK: &str = "Test Quick Exit";
const KILL: &str = "Name:Test Ember Fall\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Destroy target creature.";
fn scene(extra: bool) -> Script {
    let mut sc = Scenario::new(
        GameConfig::commander(3),
        forge_test_catalog(&[NEST, SPELL, KILL], &[]),
        614,
    );
    sc.turn(A, Step::PostcombatMain);
    for p in [A, B, C] {
        sc.library(p, "Forest", 10);
    }
    sc.cards(A, Library, &[QUICK, QUICK]);
    sc.cards(A, Hand, &[NAME, "Test Ember Fall"]);
    sc.card(A, Exile, "Mountain");
    if extra {
        sc.card(A, Battlefield, NAME);
    }
    sc.card(B, Battlefield, NAME);
    Script::new(sc.build())
}
#[test]
fn only_cards_of_this_trigger_remaining_in_exile_deal_damage() {
    for played in 0..=2 {
        let mut s = scene(true);
        let spell = s.find(A, Hand, NAME).unwrap();
        let text = rules_text(s.st.card_def(spell)).join(" ");
        assert!(
            text.contains(
                "deals 2 damage to each opponent for each of those cards that are still exiled"
            ),
            "{text}"
        );
        s.cast(NAME).pass_all().pass_all();
        assert_eq!(s.st.delayed.len(), 1);
        let source = s.st.delayed[0].source;
        assert_eq!(s.st.delayed[0].objects.len(), 2);
        assert_eq!(s.st.delayed[0].objects, s.st.lasting[0].objects);
        for _ in 0..played {
            s.cast(QUICK).pass_all();
        }
        s.cast("Test Ember Fall").target_object(source).pass_all();
        assert!(!s.st.still_there(source));
        s.pass_all();
        assert_eq!(s.st.turn.step, Step::End);
        assert!(s.st.lasting.is_empty() && s.st.delayed.is_empty());
        assert!(player_view(&s.st, B).lasting.is_empty());
        assert!(!s.can_cast(QUICK));
        assert_eq!(s.st.stack.len(), 1);
        let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
        let n = s.events.len();
        for g in [&mut s, &mut saved] {
            g.pass_all();
            assert_eq!(g.st.player(A).life, 40 + 2 * played);
            for p in [B, C] {
                assert_eq!(g.st.player(p).life, 40 - 2 * (2 - played));
            }
        }
        assert_eq!(&s.events[n..], saved.events);
        assert_eq!(s.st.state_hash(), saved.st.state_hash());
    }
}
#[test]
fn count_is_measured_at_resolution_and_a_card_that_returned_is_new() {
    let mut s = scene(false);
    s.cast(NAME).pass_all().pass_all();
    let old = s.st.delayed[0].objects[0];
    s.pass_all();
    assert_eq!(s.st.stack.last().unwrap().remembered, [old]);
    move_object(&mut s.st, old, Graveyard, LibraryPosition::Top, None);
    let card = s.find(A, Graveyard, QUICK).unwrap();
    move_object(&mut s.st, card, Exile, LibraryPosition::Top, None);
    assert_ne!(s.find(A, Exile, QUICK), Some(old));
    s.pass_all();
    assert_eq!(s.st.player(B).life, 40);
    assert_eq!(s.st.player(C).life, 40);
}
#[test]
fn zero_cards_still_schedules_an_end_step_trigger() {
    let mut s = scene(false);
    s.cast(NAME).pass_all();
    let id = s.find(A, Battlefield, NAME).unwrap();
    s.cast("Test Ember Fall")
        .target_object(id)
        .pass_all()
        .pass_all();
    assert!(s.st.lasting.is_empty());
    assert!(s.st.delayed[0].objects.is_empty());
    s.pass_all();
    assert_eq!(s.st.stack.len(), 1);
    s.pass_all();
    assert_eq!(s.st.player(B).life, 40);
}
#[test]
fn the_delay_and_its_link_are_required() {
    for bad in [
        NEST.replace("RememberObjects$ Remembered | ", ""),
        NEST.replace("ValidPlayer$ You", "ValidPlayer$ Opponent"),
        NEST.replace("ValidExile", "ValidGraveyard"),
        NEST.replace("deals 2", "deals 3"),
        NEST.replace("Player.Opponent", "Player"),
        NEST.replace("DamageAll |", "DamageAll | DamageSource$ Targeted |"),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
