//! D-2249. See docs/rules-notes/d2249-mutation-count.md.
use card_model::describe::rules_text;
use engine_core::{
    ChoiceKind, GameConfig, ObjectId, OptionDesc, PlayerId, Response, layers::chars,
    testing::Scenario, turn::Step, zones::Zone::*,
};
use harness::{forge_test_blockers, forge_test_catalog, load_json, save_json, script::Script};

const A: PlayerId = PlayerId(0);
const B: PlayerId = PlayerId(1);
const FOX: &str = "Name:Test Moss Fox\nManaCost:1\nTypes:Creature Fox\nPT:1/2\nOracle:";
const FLASH: &str = "Name:Test Moss Crane\nManaCost:3\nTypes:Creature Bird\nPT:3/2\nK:Mutate:1\nK:Flash\nOracle:Text.";
const SEEKER: &str = "Name:Test Moss Elk\nManaCost:4\nTypes:Creature Elk\nPT:3/3\nK:Mutate:1\n\
T:Mode$ Mutates | ValidCard$ Card.Self | Execute$ See | TriggerDescription$ Text.\n\
SVar:See:DB$ DigUntil | Amount$ N | Defined$ You | Valid$ Permanent | ValidDescription$ permanent | RevealedDestination$ Exile | FoundDestination$ Exile | RememberFound$ True | SubAbility$ Put\n\
SVar:Put:DB$ ChangeZone | Defined$ Remembered | Origin$ Exile | Destination$ Battlefield | SubAbility$ End\n\
SVar:End:DB$ Cleanup | ClearRemembered$ True\nSVar:N:Count$TimesMutated\nOracle:Text.";
const DRAIN: &str = "Name:Test Moss Rat\nManaCost:2\nTypes:Creature Rat\nPT:2/2\nK:Mutate:1\n\
T:Mode$ Mutates | ValidCard$ Card.Self | Execute$ Drain | TriggerDescription$ Text.\n\
SVar:Drain:DB$ LoseLife | Defined$ Opponent | LifeAmount$ N | SubAbility$ Gain\n\
SVar:Gain:DB$ GainLife | Defined$ You | LifeAmount$ N\nSVar:N:Count$TimesMutated\nOracle:Text.";
const CALL: &str = "Name:Test Moss Cat\nManaCost:2\nTypes:Creature Cat\nPT:3/1\nK:Mutate:1\n\
T:Mode$ Mutates | ValidCard$ Card.Self | Execute$ Lift | TriggerDescription$ Text.\n\
SVar:Lift:DB$ PumpAll | ValidCards$ Creature.StrictlyOther+YouCtrl | NumAtt$ +N | NumDef$ +N\nSVar:N:Count$TimesMutated\nOracle:Text.";
const PING: &str = "Name:Test Moss Swift\nManaCost:2\nTypes:Creature Bird\nPT:2/3\nK:Mutate:1\n\
A:AB$ DealDamage | Cost$ T | ValidTgts$ Any | NumDmg$ N | SpellDescription$ Text.\nSVar:N:Count$TimesMutated\nOracle:Text.";
const COPY: &str = "Name:Test Moss Mirror\nManaCost:0\nTypes:Instant\nA:SP$ CopyPermanent | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const DESTROY: &str = "Name:Test Moss Ash\nManaCost:0\nTypes:Instant\nA:SP$ Destroy | ValidTgts$ Creature | SpellDescription$ Text.\nOracle:Text.";
const TOOL: &str = "Name:Test Moss Tool\nManaCost:1\nTypes:Artifact\nOracle:";
const AURA: &str =
    "Name:Test Moss Finish\nManaCost:1\nTypes:Enchantment Aura\nK:Enchant:Artifact\nOracle:Text.";

fn scene(extra: &[&str]) -> Scenario {
    let mut cards = vec![FOX, FLASH, SEEKER, COPY, DESTROY, TOOL, AURA];
    cards.extend_from_slice(extra);
    let mut sc = Scenario::new(
        GameConfig::commander(2),
        forge_test_catalog(&cards, &[]),
        2249,
    );
    sc.turn(A, Step::PrecombatMain);
    sc.library(B, "Forest", 8);
    sc.cards(A, Battlefield, &["Forest"; 5]);
    sc
}

fn mutate(s: &mut Script, name: &str, target: ObjectId, above: bool) {
    s.cast_with(name).target_object(target).pay().pass_all();
    s.pick("merge", |_, o| *o == OptionDesc::Mutate { above });
}

#[test]
fn count_again_at_resolution_and_keep_the_last_count_after_the_source_leaves() {
    let mut sc = scene(&[]);
    let host = sc.card(A, Battlefield, "Test Moss Fox");
    let spells = sc.cards(
        A,
        Hand,
        &["Test Moss Elk", "Test Moss Crane", "Test Moss Ash"],
    );
    sc.cards(
        A,
        Library,
        &[
            "Swamp",
            "Island",
            "Forest",
            "Test Moss Mirror",
            "Mountain",
            "Plains",
            "Test Moss Mirror",
        ],
    );
    let mut s = Script::new(sc.build());
    let text = rules_text(s.st.card_def(spells[0])).join(" ");
    assert!(
        text.contains("mutated") && text.contains("permanent cards"),
        "{text}"
    );
    mutate(&mut s, "Test Moss Elk", host, true);
    assert_eq!(s.st.stack.len(), 1);
    mutate(&mut s, "Test Moss Crane", host, false);
    assert_eq!(s.st.stack.len(), 2);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Mountain").is_some());
    assert!(s.find(A, Battlefield, "Plains").is_some());
    assert_eq!(s.st.zones.list(Library, A).len(), 4);
    s.cast("Test Moss Ash")
        .target_object(host)
        .pass_all()
        .respond(Response::Order(vec![0, 1, 2]))
        .keep_graveyard_order();
    assert_eq!(s.st.stack.len(), 1);
    let mut saved = Script::new(load_json(&save_json(&s.st)).unwrap());
    for g in [&mut s, &mut saved] {
        g.pass_all();
        assert_eq!(g.st.zones.list(Library, A).len(), 1);
        assert!(g.find(A, Library, "Swamp").is_some());
        assert!(g.find(A, Battlefield, "Island").is_some());
        assert_eq!(g.st.zones.exile.len(), 2);
    }
    assert_eq!(s.st.state_hash(), saved.st.state_hash());
}

#[test]
fn an_already_merged_permanent_counts_prior_merges_and_aura_hosts_precede_the_entry_batch() {
    let mut sc = scene(&[]);
    let host = sc.card(A, Battlefield, "Test Moss Fox");
    sc.cards(A, Hand, &["Test Moss Elk", "Test Moss Crane"]);
    sc.cards(A, Library, &["Swamp", "Test Moss Finish", "Test Moss Tool"]);
    let mut s = Script::new(sc.build());
    mutate(&mut s, "Test Moss Crane", host, false);
    mutate(&mut s, "Test Moss Elk", host, false);
    s.pass_all();
    assert!(s.find(A, Battlefield, "Test Moss Tool").is_some());
    assert!(s.find(A, Exile, "Test Moss Finish").is_some());
    assert!(s.find(A, Library, "Swamp").is_some());
}

#[test]
fn a_short_library_still_puts_all_available_permanents_onto_the_battlefield() {
    let mut sc = scene(&[]);
    let host = sc.card(A, Battlefield, "Test Moss Fox");
    sc.cards(A, Hand, &["Test Moss Elk", "Test Moss Crane"]);
    sc.cards(A, Library, &["Test Moss Ash", "Island", "Test Moss Mirror"]);
    let mut s = Script::new(sc.build());
    mutate(&mut s, "Test Moss Crane", host, true);
    mutate(&mut s, "Test Moss Elk", host, true);
    s.pass_all();
    assert!(s.st.zones.list(Library, A).is_empty());
    assert!(s.find(A, Battlefield, "Island").is_some());
    assert_eq!(s.st.zones.exile.len(), 2);
}

#[test]
fn copying_a_merged_permanent_copies_the_trigger_without_copying_its_history() {
    let mut sc = scene(&[DRAIN]);
    let host = sc.card(A, Battlefield, "Test Moss Fox");
    sc.cards(
        A,
        Hand,
        &["Test Moss Rat", "Test Moss Mirror", "Test Moss Crane"],
    );
    let mut s = Script::new(sc.build());
    mutate(&mut s, "Test Moss Rat", host, true);
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (41, 39));
    s.cast("Test Moss Mirror").target_object(host).pass_all();
    let token = *s
        .st
        .zones
        .battlefield
        .iter()
        .find(|&&id| s.st.object(id).is_token)
        .unwrap();
    assert!(s.st.object(token).merged.is_empty());
    mutate(&mut s, "Test Moss Crane", token, false);
    s.pass_all();
    assert_eq!((s.st.player(A).life, s.st.player(B).life), (42, 38));
}

#[test]
fn each_bonus_locks_in_at_resolution_only_for_other_creatures() {
    let mut sc = scene(&[CALL]);
    let host = sc.card(A, Battlefield, "Test Moss Fox");
    let other = sc.card(A, Battlefield, "Test Moss Fox");
    sc.cards(A, Hand, &["Test Moss Cat", "Test Moss Crane"]);
    let mut s = Script::new(sc.build());
    mutate(&mut s, "Test Moss Cat", host, false);
    s.pass_all();
    assert_eq!(chars(&s.st, other).power, Some(2));
    mutate(&mut s, "Test Moss Crane", host, false);
    s.pass_all();
    assert_eq!(chars(&s.st, other).power, Some(4));
    assert_eq!(chars(&s.st, host).power, Some(1));
}

#[test]
fn a_damage_activation_reads_the_departed_source_even_after_reload() {
    let mut sc = scene(&[PING]);
    let host = sc.card(A, Battlefield, "Test Moss Swift");
    sc.cards(A, Hand, &["Test Moss Crane", "Test Moss Ash"]);
    let mut s = Script::new(sc.build());
    mutate(&mut s, "Test Moss Crane", host, false);
    s.activate("Test Moss Swift").target_player(B).pay();
    s.cast("Test Moss Ash")
        .target_object(host)
        .pass_all()
        .respond(Response::Order(vec![0, 1]))
        .keep_graveyard_order();
    assert_eq!(s.kind(), ChoiceKind::Priority);
    let mut s = Script::new(load_json(&save_json(&s.st)).unwrap());
    s.pass_all();
    assert_eq!(s.st.player(B).life, 39);
}

#[test]
fn other_counts_and_partial_destination_chains_stay_blocked() {
    for bad in [
        SEEKER.replace("Count$TimesMutated", "Count$TimesMutated/Plus.1"),
        SEEKER.replace("Valid$ Permanent", "Valid$ Creature"),
        SEEKER.replace("FoundDestination$ Exile", "FoundDestination$ Graveyard"),
        SEEKER.replace("Defined$ Remembered", "Defined$ Self"),
        SEEKER.replace("ClearRemembered$ True", "ClearRemembered$ False"),
        SEEKER.replace(
            "ClearRemembered$ True",
            "ClearRemembered$ True | FutureConstraint$ True",
        ),
    ] {
        assert!(!forge_test_blockers(&bad).is_empty(), "{bad}");
    }
}
