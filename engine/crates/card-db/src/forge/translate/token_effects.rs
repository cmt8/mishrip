//! D-2041. Create tokens or apply copiable values.
//! Keep this storage off the stack when translating nested grants.
use super::{Chain, Rd, Tx, at_eot, keywords, require_fields, shape};
use card_model::{
    AbilityDef, ActivationZone, Amount, Body, CardDest, CardType, Cmp, Condition, CopyExcept,
    CopyWhat, Effect, Mode, ObjRef, PlayerRef, Selector, TargetFilter, Trigger, TriggerStep, Who,
};

impl<'a> Tx<'a> {
    /// CR 608.2h, 707.10. Both branches read the original payment
    /// snapshot. With exactly one sacrifice, matching one permanent
    /// and matching at least one permanent are equivalent.
    fn sacrificed_token_count(&mut self, rd: &Rd<'a>) -> Option<Effect> {
        use card_model::SacrificeMeasure;
        let cost = rd.rec.get("Cost")?;
        let price = cost.strip_prefix("Sac<1/")?.strip_suffix('>')?;
        if price.contains(['<', '>'])
            || !matches!(price.split('/').next()?, "Creature" | "Creature.Other")
        {
            return None;
        }
        let script = rd.rec.get("TokenScript")?;
        let amount = rd.rec.get("TokenAmount")?;
        require_fields(
            rd.rec,
            &[
                ("AB", "Token"),
                ("Cost", cost),
                ("TokenScript", script),
                ("TokenAmount", amount),
            ],
        )?;
        if script.is_empty() || script.contains(',') {
            return None;
        }
        let (test, branches) = self
            .svar(amount)?
            .strip_prefix("Count$Compare ")?
            .split_once(" EQ1.")?;
        let (yes, no) = branches.split_once('.')?;
        let fallback = no.parse::<u32>().ok()?;
        let yes = self.svar(yes)?;
        let test = self.svar(test)?;
        if yes != "Sacrificed$CardToughness" || !test.starts_with("Sacrificed$Valid ") {
            return None;
        }
        let test @ Amount::PaidSacrifice(SacrificeMeasure::OfType(_)) = self.expr_text(test, 1)?
        else {
            return None;
        };
        rd.get("TokenScript");
        rd.get("TokenAmount");
        self.ordinary_token(script);
        let make = |count| {
            Box::new(Effect::CreateToken {
                who: PlayerRef::You,
                token: script.into(),
                count,
            })
        };
        Some(Effect::IfElse {
            test: Condition::Compare {
                amount: test,
                cmp: Cmp::AtLeast,
                n: 1,
            },
            then: make(Amount::PaidSacrifice(SacrificeMeasure::Toughness)),
            otherwise: make(Amount::Fixed(fallback)),
        })
    }

    pub(super) fn token_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        root: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let kind = rec.head()?.0;
        if root
            && !triggered
            && kind == "AB"
            && !self.has_x_cost
            && !self.in_delayed
            && !self.in_effect
            && self.granting == 0
            && let Some(effect) = self.sacrificed_token_count(rd)
        {
            return Some(effect);
        }
        let out = {
            // CR 603.2. A repeated window on the root token
            // instruction must agree with its trigger.
            if triggered
                && root
                && kind == "DB"
                && self.trig.phase == Some(card_model::PhaseBoundary::Combat)
                && rec.get("ActivationPhases") == Some("BeginCombat->EndCombat")
            {
                rd.get("ActivationPhases");
            }
            // A DB entry instruction can suppress its own text.
            // The trigger supplies the description (D-1028).
            if kind == "DB"
                && triggered
                && self.trig.entered
                && rd.rec.get("Secondary") == Some("True")
            {
                rd.get("Secondary");
            }
            let script = rd.get("TokenScript");
            // D-751. A single literal token script always uses
            // its own printed type and color words.
            if script.is_some_and(|s| {
                !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            }) && rd.rec.get("LockTokenScript") == Some("True")
                && rd.rec.get("TokenOwner").is_none()
            {
                rd.get("LockTokenScript");
            }
            let owner = rd.get("TokenOwner");
            let shared = owner == Some("TargetedAndYou");
            let slot = if shared {
                if rd.rec.get("Defined").is_some() {
                    self.block("param:target+Defined");
                    return None;
                }
                Some(self.shared_opponent(rd, chain)?)
            } else {
                self.target(rd, chain, false)
            };
            let count = self.amount(rd.get("TokenAmount").unwrap_or("1"), chain);
            // TokenEffect uses the link's player targets by default, like
            // ThisTargetedPlayer. Targeted and TargetedPlayer instead refer to
            // the chain's targets. An Aura can explicitly name its
            // creator and target a permanent as its host instead.
            let who = match (slot, owner) {
                (Some(i), Some("You"))
                    if script.is_some_and(|s| self.known.aura_tokens.contains(s))
                        && matches!(
                            rd.rec.get("AttachedTo"),
                            Some("Targeted" | "ThisTargetedCard")
                        )
                        && chain.targets[i as usize].allows_permanents()
                        && !chain.targets[i as usize].allows_players()
                        && chain.fresh_group.is_none_or(|(_, n)| n == 1) =>
                {
                    Some(PlayerRef::You)
                }
                (Some(i), _)
                    if !matches!(
                        chain.targets[i as usize],
                        TargetFilter::Player | TargetFilter::Opponent
                    ) =>
                {
                    self.block("Token:target not the creator");
                    return None;
                }
                (Some(i), None | Some("ThisTargetedPlayer" | "TargetedAndYou")) => {
                    Some(PlayerRef::Target(i))
                }
                (_, Some("Targeted" | "TargetedPlayer"))
                    if chain.targets.len() == 1 && chain.targets[0].allows_players() =>
                {
                    chain.refers_to_targets.set(true);
                    Some(PlayerRef::Target(0))
                }
                (Some(_), _) => {
                    self.block("Token:target not the creator");
                    return None;
                }
                (None, None) => Some(PlayerRef::You),
                // D-1451. These are sets of players, so a
                // controller qualifying twice still creates once.
                (None, Some("Player.controlsEnchantment,controlsArtifact")) => {
                    Some(PlayerRef::ArtifactOrEnchantmentControllers)
                }
                (None, Some(name)) if name.starts_with("Player.controlsCreature_EQ") => {
                    let count = name.strip_prefix("Player.controlsCreature_EQ")?;
                    if self.svar(count)? != "PlayerCountPlayers$LowestValid Creature.YouCtrl" {
                        self.block("Token:expected the lowest creature count");
                        return None;
                    }
                    Some(PlayerRef::FewestCreatureControllers)
                }
                (None, Some("Player")) => Some(PlayerRef::Each),
                (None, Some("Player.Opponent" | "Opponent")) => Some(PlayerRef::EachOpponent),
                // CR 603.3a, 603.10a. For this permanent's own leaves trigger
                // its last controller is also the controller of the trigger.
                (None, Some("TriggeredCardController"))
                    if triggered
                        && kind == "DB"
                        && self.trig.died_or_exiled
                        && self.trig.it_is_this
                        && !self.in_delayed =>
                {
                    Some(PlayerRef::You)
                }
                (None, Some("TriggeredCardOwner"))
                    if root
                        && triggered
                        && kind == "DB"
                        && self.trig.left
                        && self.trig.it_is_this
                        && !self.in_effect
                        && !self.in_delayed
                        && self.granting == 0
                        && matches!(count, Some(Amount::DepartedCounters(Some(_))))
                        && rd.rec.get("TokenTapped") == Some("True")
                        && rd.rec.get("SubAbility").is_none() =>
                {
                    Some(PlayerRef::DepartedOwner)
                }
                (None, Some(name)) => {
                    self.one_player(name, chain, triggered, "param:Token.TokenOwner=")
                }
            };
            let Some(script) = script else {
                self.block("Token:no-script");
                return None;
            };
            // "Create a tapped … token": Forge tests only that the key is there
            // (`TokenEffectBase`); every script writes `True`. The token enters tapped
            // (CR 110.5b), so it is not tapped by anything and nothing triggers.
            let tapped = match rd.get("TokenTapped") {
                None => false,
                Some("True") => true,
                Some(other) => {
                    self.block(format!("param:Token.TokenTapped {}", shape(other)));
                    return None;
                }
            };
            // "…that's attacking": put onto the battlefield attacking (CR 508.4; Forge
            // `TokenEffectBase.addToCombat`). `True` leaves the choice of what it attacks
            // to its controller; a named defender ("Remembered", "TriggeredDefender") is
            // not compiled.
            let attacking = match rd.get("TokenAttacking") {
                None => false,
                Some("True") => true,
                Some(other) => {
                    self.block(format!("param:Token.TokenAttacking={}", shape(other)));
                    return None;
                }
            };
            let scripts: Vec<_> = script.split(',').map(str::trim).collect();
            if scripts.len() > 1 {
                if tapped
                    || attacking
                    || shared
                    || who != Some(PlayerRef::You)
                    || slot.is_some()
                    || rd.rec.get("PumpKeywords").is_some()
                    || scripts.iter().any(|s| s.is_empty())
                {
                    self.block("Token:mixed scripts need ordinary tokens for you");
                    return None;
                }
                for name in &scripts {
                    self.ordinary_token(name);
                }
            } else {
                self.token_script(script);
            }
            let sized = self.known.sized_tokens.contains(script);
            let fixed = self.known.fixed_toughness_tokens.get(script).copied();
            let stats = match (rd.get("TokenPower"), rd.get("TokenToughness")) {
                (None, None) if !sized && fixed.is_none() => None,
                (Some(p), None) if let Some(toughness) = fixed => {
                    let power = self.token_stat(p, chain)?;
                    Some(Box::new((power, Amount::Fixed(toughness))))
                }
                (Some(p), Some(t)) if sized => {
                    let power = self.token_stat(p, chain)?;
                    let toughness = self.token_stat(t, chain)?;
                    Some(Box::new((power, toughness)))
                }
                _ => {
                    self.block("Token:mismatched base power and toughness");
                    return None;
                }
            };
            let (count, who) = (count?, who?);
            // CR 303.4i. A single specified host, including the object
            // just put onto the battlefield by the preceding link.
            let host = match (
                self.known.aura_tokens.contains(script),
                rd.rec.get("AttachedTo"),
            ) {
                (false, None) => None,
                (true, Some(name))
                    if !tapped
                        && !attacking
                        && !shared
                        && stats.is_none()
                        && who == PlayerRef::You
                        && count == Amount::Fixed(1)
                        && rd.rec.get("AtEOT").is_none()
                        && match name {
                            "ThisTargetedCard" => slot.is_some(),
                            // CR 400.7j. The previous instruction
                            // returned the exact graveyard card
                            // identified by the death trigger.
                            "TriggeredNewCardLKICopy" => {
                                triggered
                                    && self.trig.died
                                    && slot.is_none()
                                    && chain.noted_at.is_none()
                                    && rd.rec.get("SubAbility").is_none()
                                    && matches!(
                                        chain.effects.last(),
                                        Some(
                                            Effect::ReturnToBattlefield {
                                                what: ObjRef::TriggeringCard
                                            } | Effect::PutInto {
                                                what: ObjRef::TriggeringCard,
                                                to: CardDest::Battlefield { .. },
                                                ..
                                            }
                                        )
                                    )
                            }
                            "Targeted" if slot.is_some() => chain.targets.len() == 1,
                            "Self" => self.permanent() && !self.in_spell,
                            "Targeted" => {
                                chain.targets.len() == 1
                                    && chain.fresh_group.is_none_or(|(_, n)| n == 1)
                                    && chain
                                        .target_moved
                                        .is_none_or(|(_, zone)| zone == "Battlefield")
                            }
                            _ => triggered && self.trig.entered && self.trig.named(name).is_some(),
                        } =>
                {
                    if name == "TriggeredNewCardLKICopy" {
                        rd.get("AttachedTo");
                        let returned = chain.effects.pop()?;
                        let noted = self.note(returned, "ChangeZone", chain)?;
                        chain.effects.push(noted);
                        Some(ObjRef::Noted)
                    } else if let Some(i) = slot {
                        // ThisTargetedCard means just this target word. A
                        // later link cannot add targets to bare Targeted.
                        if rd.get("AttachedTo") == Some("Targeted") {
                            chain.refers_to_targets.set(true);
                        }
                        Some(ObjRef::Target(i))
                    } else {
                        Some(self.object_at(rd, "AttachedTo", chain, triggered)?)
                    }
                }
                _ => {
                    self.block("Token:Aura host");
                    return None;
                }
            };
            let create = |who, count| {
                let token = script.to_string();
                if let Some(host) = host {
                    Effect::CreateAuraToken { token, host }
                } else if let Some(stats) = &stats {
                    Effect::CreateSizedToken {
                        token,
                        count,
                        who,
                        stats: stats.clone(),
                        tapped,
                        attacking,
                    }
                } else if attacking {
                    Effect::CreateAttackingToken {
                        token,
                        count,
                        who,
                        tapped,
                    }
                } else if tapped {
                    Effect::CreateTappedToken { token, count, who }
                } else {
                    Effect::CreateToken { token, count, who }
                }
            };
            if let Some(grant) = rd.get("PumpKeywords") {
                if shared || host.is_some() || who != PlayerRef::You {
                    self.block("Token:keyword grant for these recipients");
                    return None;
                }
                let mut gains = Vec::new();
                for word in grant.split('&').map(str::trim) {
                    let Some(ks) = keywords(word) else {
                        self.block(format!("Token:keyword {}", shape(word)));
                        return None;
                    };
                    gains.extend(ks);
                }
                let until_end_of_turn = match rd.get("PumpDuration") {
                    None => false,
                    Some("EOT" | "EndOfTurn") => true,
                    Some(other) => {
                        self.block(format!("Token:keyword duration {}", shape(other)));
                        return None;
                    }
                };
                Effect::GrantCreatedTokens {
                    create: Box::new(create(who, count)),
                    keywords: gains,
                    until_end_of_turn,
                }
            } else if scripts.len() > 1 {
                Effect::Together(
                    scripts
                        .into_iter()
                        .map(|name| Effect::CreateToken {
                            token: name.to_string(),
                            count: count.clone(),
                            who,
                        })
                        .collect(),
                )
            } else if shared {
                Effect::Together(vec![
                    create(PlayerRef::You, count.clone()),
                    create(who, count),
                ])
            } else {
                create(who, count)
            }
        };
        Some(out)
    }

    pub(super) fn copy_permanent(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        root: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let kind = rec.head()?.0;
        let out = {
            // D-781. A target in a graveyard is a card. Retain
            // its identity through the ordinary target recheck.
            let grave = rec.get("TgtZone") == Some("Graveyard");
            if grave {
                rd.get("TgtZone");
                if !rec.get("ValidTgts").is_some_and(|ts| {
                    ts.split(',').all(|t| {
                        matches!(
                            t.trim().split('.').next(),
                            Some(
                                "Permanent"
                                    | "Creature"
                                    | "Artifact"
                                    | "Land"
                                    | "Enchantment"
                                    | "Planeswalker"
                                    | "Battle"
                            )
                        )
                    })
                }) || rec.get("TargetMin").unwrap_or("1") != "1"
                    || rec.get("TargetMax").unwrap_or("1") != "1"
                {
                    self.block("CopyPermanent:need one permanent card in a graveyard");
                    return None;
                }
            }
            let what = match rd.get("Populate") {
                // CR 607.2a. The source's paired exile activation supplies
                // this target. Targeted is the same single card.
                None if root
                    && kind == "AB"
                    && !triggered
                    && !self.in_effect
                    && self.granting == 0
                    && self.from_zone == ActivationZone::Battlefield
                    && self.permanent()
                    && chain.targets.is_empty()
                    && rec.get("TgtZone") == Some("Exile")
                    && rec.get("ValidTgts") == Some("Creature.IsImprinted+ExiledWithSource")
                    && rec.get("Defined") == Some("Targeted")
                    && rec.get("SubAbility").is_none() =>
                {
                    rd.get("TgtZone");
                    rd.get("ValidTgts");
                    rd.get("Defined");
                    chain.targets.push(TargetFilter::LinkedExiledCreature);
                    CopyWhat::Obj(ObjRef::Target(0))
                }
                // D-1516. This token is created during resolution of
                // the cast trigger, even if the spell has already left.
                None if root
                    && triggered
                    && kind == "DB"
                    && self.trig.cast_this
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && rec.get("Defined") == Some("TriggeredSpellAbility") =>
                {
                    require_fields(
                        rec,
                        &[
                            ("DB", "CopyPermanent"),
                            ("Defined", "TriggeredSpellAbility"),
                            ("NonLegendary", "True"),
                        ],
                    )?;
                    rd.get("Defined");
                    CopyWhat::CastSpellToken
                }
                // D-1400. The complete ability must establish one permanent.
                None if root
                    && triggered
                    && kind == "DB"
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && rec.get("Defined") == Some("TriggeredSpellAbilityTargets") =>
                {
                    require_fields(
                        rec,
                        &[
                            ("DB", "CopyPermanent"),
                            ("Defined", "TriggeredSpellAbilityTargets"),
                            ("Choices", "Card"),
                            ("NonLegendary", "True"),
                        ],
                    )?;
                    rd.get("Defined");
                    rd.get("Choices");
                    CopyWhat::OriginalCastTarget
                }
                // D-1667. Validate the single sacrifice on the complete activation.
                None if root
                    && !triggered
                    && kind == "AB"
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && rec.get("Defined") == Some("Sacrificed") =>
                {
                    let mut fields = vec![
                        ("AB", "CopyPermanent"),
                        ("Cost", rec.get("Cost")?),
                        ("Defined", "Sacrificed"),
                    ];
                    if let Some(n) = rec.get("NumCopies") {
                        fields.push(("NumCopies", n));
                    }
                    require_fields(rec, &fields)?;
                    rd.get("Defined");
                    CopyWhat::SacrificedPermanent
                }
                // D-1351. Validate the creature filter on the complete ability.
                None if root
                    && triggered
                    && self.trig.discarded
                    && !grave
                    && self.granting == 0
                    && !self.in_effect
                    && !self.in_delayed
                    && rec.get("Defined") == Some("TriggeredCard")
                    && rec.get("ValidTgts").is_none()
                    && rec.get("SubAbility").is_none() =>
                {
                    rd.get("Defined");
                    CopyWhat::DiscardedCreature
                }
                None if root
                    && !triggered
                    && kind == "AB"
                    && self.permanent()
                    && self.granting == 0
                    && !self.in_effect
                    && !grave
                    && rec.get("Defined") == Some("Imprinted.ExiledWithSource") =>
                {
                    require_fields(
                        rec,
                        &[
                            ("AB", "CopyPermanent"),
                            ("Cost", rec.get("Cost")?),
                            ("Defined", "Imprinted.ExiledWithSource"),
                            ("Choices", "Card"),
                            ("PumpKeywords", "Haste"),
                            ("AtEOT", "Exile"),
                        ],
                    )?;
                    rd.get("Defined");
                    rd.get("Choices");
                    CopyWhat::LinkedCard
                }
                // D-2153. Resolve each rider choice independently,
                // including the next instruction when it repeats.
                None if triggered
                    && kind == "DB"
                    && !grave
                    && self.in_trigger
                    && !self.in_effect
                    && !self.in_delayed
                    && self.granting == 0
                    && self.trig.it_is_this
                    && self.trig.it.contains(&"TriggeredAttacker")
                    && self.permanent()
                    && rec.get("Defined").is_none()
                    && rec.get("ValidTgts").is_none()
                    && rec.get("Choices") == Some("Creature.nonLegendary+SaddledThisTurn") =>
                {
                    let base = rd.get("Choices")?.strip_suffix("+SaddledThisTurn")?;
                    CopyWhat::Choose(Selector {
                        combat_relation: Some(card_model::CombatRelation::SaddledSource),
                        ..self.permanent_selector(base)?
                    })
                }
                None if !root
                    && kind == "DB"
                    && triggered
                    && !grave
                    && self.trig.it.contains(&"TriggeredAttacker")
                    && chain.targets.is_empty()
                    && matches!(
                        chain.effects.as_slice(),
                        [Effect::DoubleCounters {
                            what: ObjRef::Triggering,
                            kind: None
                        }]
                    )
                    && rec.get("AttachedTo") == Some("TriggeredAttackerLKICopy") =>
                {
                    require_fields(
                        rec,
                        &[
                            ("DB", "CopyPermanent"),
                            (
                                "Defined",
                                "Valid Permanent.!token+AttachedTo TriggeredAttackerLKICopy",
                            ),
                            ("AttachedTo", "TriggeredAttackerLKICopy"),
                        ],
                    )?;
                    rd.get("Defined");
                    rd.get("AttachedTo");
                    CopyWhat::AttachedNontokens
                }
                // CR 201.2b. This is a single selection with any
                // number of models, each copied exactly once.
                None if root
                    && triggered
                    && kind == "DB"
                    && !grave
                    && rec.get("WithDifferentNames") == Some("True") =>
                {
                    let which = rd.get("Choices")?;
                    rd.get("WithDifferentNames");
                    require_fields(
                        rec,
                        &[
                            ("DB", "CopyPermanent"),
                            ("Choices", which),
                            ("WithDifferentNames", "True"),
                        ],
                    )?;
                    let selector = self.permanent_selector(which)?;
                    if selector.token != Some(true) || selector.controller != Who::You {
                        self.block("CopyPermanent:expected tokens you control");
                        return None;
                    }
                    CopyWhat::ChooseDifferentNames(selector)
                }
                // D-1559, D-1661. A single nontargeted choice on resolution.
                None if root
                    && triggered
                    && kind == "DB"
                    && matches!(
                        rec.get("Choices"),
                        Some("Enchantment.nonLegendary+YouCtrl" | "Card.token+nonSaga+YouCtrl")
                    ) =>
                {
                    let which = rd.get("Choices")?;
                    require_fields(
                        rec,
                        &[
                            ("DB", "CopyPermanent"),
                            ("Choices", which),
                            ("ChoiceTitle", rd.get("ChoiceTitle")?),
                        ],
                    )?;
                    CopyWhat::Choose(self.permanent_selector(which)?)
                }
                None if rec.get("ValidTgts").is_none()
                    && rec.get("Defined").is_none()
                    && rec.get("SubAbility").is_none()
                    && !grave
                    && matches!(
                        rec.get("Choices"),
                        Some(
                            "Artifact.YouCtrl,Creature.YouCtrl"
                                | "Creature.YouCtrl,Artifact.YouCtrl"
                                | "Creature.YouCtrl"
                                | "Artifact.YouCtrl"
                        )
                    ) =>
                {
                    CopyWhat::Choose(self.permanent_selector(rd.get("Choices")?)?)
                }
                Some("True")
                    if rd.rec.get("ValidTgts").is_none() && rd.rec.get("Defined").is_none() =>
                {
                    CopyWhat::Populate
                }
                Some(_) => {
                    self.block("param:CopyPermanent.Populate");
                    return None;
                }
                // CR 115.1a. The sole target supplies the
                // controller for the resolution-time selection.
                None if rec.head() == Some(("SP", "CopyPermanent"))
                    && chain.targets.is_empty()
                    && rec.get("ValidTgts") == Some("Player")
                    && rec.get("Defined") == Some("Valid Creature.TargetedPlayerCtrl")
                    && rec.get("SubAbility").is_none()
                    && rec.get("TargetMin").is_none()
                    && rec.get("TargetMax").is_none() =>
                {
                    rd.get("Defined");
                    CopyWhat::EachOfPlayer {
                        what: self.permanent_selector("Creature")?,
                        target: self.target_slots(rd, chain, false)?,
                    }
                }
                None => match self.target(rd, chain, grave) {
                    Some(0)
                        if rec.head() == Some(("SP", "CopyPermanent"))
                            && rec.get("SubAbility").is_none()
                            && chain.fresh_group.is_some()
                            && card_model::TargetGroup::optional_permanents(
                                &chain.targets,
                                &chain.groups,
                            ) =>
                    {
                        // D-2619. Process the remaining legal targets
                        // as one batch, including any delayed action.
                        chain.fresh_group = None;
                        CopyWhat::EachTarget
                    }
                    Some(0)
                        if rec.head() == Some(("SP", "CopyPermanent"))
                            && rec.get("SubAbility").is_none()
                            && chain.fresh_group == Some((0, 1))
                            && matches!(
                                chain.groups.first().and_then(|g| g.variable),
                                Some(
                                    card_model::VariableTargets::AnyNumber
                                        | card_model::VariableTargets::ExactlyX
                                        | card_model::VariableTargets::PerOpponent {
                                            required: false
                                        }
                                )
                            )
                            && matches!(
                                chain.targets.as_slice(),
                                [TargetFilter::Creature | TargetFilter::Permanent(_)]
                            ) =>
                    {
                        // One creation event and one delayed trigger
                        // about the whole batch, including extra tokens.
                        chain.fresh_group = None;
                        CopyWhat::EachTarget
                    }
                    Some(slot) => CopyWhat::Obj(ObjRef::Target(slot)),
                    None => match rd.rec.get("Defined") {
                        Some(d)
                            if let Some(name) =
                                d.strip_prefix("ValidExile Card.Creature+YouOwn+counters_GE1_") =>
                        {
                            let counter = self.counter_kind(Some(name))?;
                            if root
                                || !triggered
                                || self.in_effect
                                || self.granting != 0
                                || !self.trig.it_is_this
                                || !self.trig.it.contains(&"TriggeredAttacker")
                                || !matches!(chain.effects.as_slice(),[Effect::PutInto{
                                    what:ObjRef::Target(0), to:CardDest::Exile, counters,..}]
                                    if counters.as_slice()==[(counter,1)])
                                || require_fields(
                                    rec,
                                    &[
                                        ("DB", "CopyPermanent"),
                                        ("Defined", d),
                                        ("TokenTapped", "True"),
                                        ("TokenAttacking", "True"),
                                        ("AtEOT", "ExileCombat"),
                                    ],
                                )
                                .is_none()
                            {
                                self.block("CopyPermanent:expected marked graveyard exile followed by attacking copies");
                                return None;
                            }
                            rd.get("Defined");
                            CopyWhat::OwnedExileCreaturesWithCounter(counter)
                        }
                        Some("ValidGraveyard Creature.YouOwn")
                            if root
                                && !triggered
                                && !self.in_effect
                                && self.granting == 0
                                && !grave
                                && rec.get("SubAbility").is_none()
                                && self.oracle_says("for each creature card in your graveyard") =>
                        {
                            rd.get("Defined");
                            CopyWhat::YourGraveyardCreatures
                        }
                        // "For each token you control, create a token that's a copy of it."
                        Some(d) if d.starts_with("Valid ") => {
                            rd.get("Defined");
                            CopyWhat::Each(self.selector(&d["Valid ".len()..])?)
                        }
                        // CR 111.12, 608.2h. Only triggers identifying a
                        // specific permanent can supply its last values.
                        Some(d) if d.ends_with("LKICopy") => {
                            let permanent = match d {
                                "TriggeredCardLKICopy" => {
                                    self.trig.entered
                                        || (self.trig.left && !self.trig.left_graveyard)
                                }
                                "TriggeredSourceLKICopy" => self.trig.combat_source,
                                "TriggeredAttackerLKICopy" => true,
                                _ => false,
                            };
                            if !triggered || !permanent || self.trig.named(d).is_none() {
                                self.block("CopyPermanent:missing triggering permanent");
                                return None;
                            }
                            CopyWhat::Obj(self.object(rd, chain, triggered)?)
                        }
                        _ => CopyWhat::Obj(self.object(rd, chain, triggered)?),
                    },
                },
            };
            let what = match rd.get("Controller") {
                None | Some("You") => what,
                // CR 111.2, 608.2b. The creator is a player target,
                // separate from the targeted object supplying values.
                Some("ParentTarget")
                    if !triggered
                        && !root
                        && self.in_spell
                        && kind == "DB"
                        && !grave
                        && chain.groups.is_empty()
                        && what == CopyWhat::Obj(ObjRef::Target(1))
                        && matches!(
                            chain.targets.as_slice(),
                            [
                                TargetFilter::Player | TargetFilter::Opponent,
                                TargetFilter::Creature | TargetFilter::Permanent(_)
                            ]
                        )
                        && require_fields(
                            rec,
                            &[
                                ("DB", "CopyPermanent"),
                                ("ValidTgts", rec.get("ValidTgts")?),
                                ("Controller", "ParentTarget"),
                            ],
                        )
                        .is_some() =>
                {
                    CopyWhat::TargetForPlayer {
                        player: 0,
                        model: 1,
                    }
                }
                Some("TriggeredCardController")
                    if self.trig.entered
                        && what == CopyWhat::Obj(ObjRef::Triggering)
                        && rd.rec.get("Defined") == Some("TriggeredCardLKICopy")
                        && rd.rec.get("AtEOT").is_none() =>
                {
                    CopyWhat::TriggeringController
                }
                Some(_) => {
                    self.block("param:CopyPermanent.Controller");
                    return None;
                }
            };
            let num = rd.get("NumCopies").unwrap_or("1");
            // D-1304. Recheck the targeted token's subtype once, then
            // create the entire group together (including replacements).
            let bonus = if matches!(what, CopyWhat::Obj(ObjRef::Target(_)))
                && rec.get("ValidTgts") == Some("Permanent.token+YouCtrl")
                && self
                    .face
                    .svars
                    .get(num)
                    .is_some_and(|s| s.starts_with("Targeted$Valid "))
            {
                let s = self
                    .svar(num)?
                    .strip_prefix("Targeted$Valid ")?
                    .strip_suffix("/Plus.1")?;
                let filter = self.selector(s)?;
                if filter.subtypes.len() != 1
                    || filter
                        != (Selector {
                            subtypes: filter.subtypes.clone(),
                            ..Default::default()
                        })
                {
                    self.block("CopyPermanent:subtype bonus");
                    return None;
                }
                Some(filter)
            } else {
                None
            };
            let count = if bonus.is_some() {
                Some(Amount::Fixed(1))
            } else {
                self.amount(num, chain)
            };
            let mut except = self.copy_except(rd)?;
            // D-229. AtEOTTrig grants an ability to the copy,
            // unlike AtEOT's single delayed triggered ability.
            if let Some(action) = rd.get("AtEOTTrig") {
                let effect = match action {
                    "Sacrifice" => Effect::SacrificeThis,
                    "Exile" => Effect::Exile { what: ObjRef::This },
                    _ => {
                        self.block("param:CopyPermanent.AtEOTTrig");
                        return None;
                    }
                };
                let indices = self.give(vec![AbilityDef::Triggered {
                    when: Trigger::BeginningOf {
                        step: TriggerStep::EndStep,
                        whose: Who::Any,
                    },
                    intervening_if: None,
                    body: Body::Effect(Mode {
                        targets: Vec::new(),
                        groups: Vec::new(),
                        effect,
                    }),
                    once_each_turn: false,
                }]);
                except.push(CopyExcept::HasAbilities(indices));
            }
            let mut gains = Vec::new();
            if let Some(ks) = rd.get("PumpKeywords") {
                for k in ks.split('&').map(str::trim) {
                    match keywords(k) {
                        Some(k) => gains.extend(k),
                        None => {
                            self.block(format!("copy:keyword {k}"));
                            return None;
                        }
                    }
                }
            }
            let tapped = match rd.get("TokenTapped") {
                None => false,
                Some("True") => true,
                Some(_) => {
                    self.block("param:CopyPermanent.TokenTapped");
                    return None;
                }
            };
            let attacking = match rd.get("TokenAttacking") {
                None => false,
                Some("True") => true,
                Some(other) => {
                    self.block(format!(
                        "param:CopyPermanent.TokenAttacking={}",
                        shape(other)
                    ));
                    return None;
                }
            };
            if self.copy_memory_only(rd.rec) {
                rd.get("RememberTokens");
            }
            if matches!(
                what,
                CopyWhat::Populate | CopyWhat::Choose(_) | CopyWhat::LinkedCard
            ) && (count != Some(Amount::Fixed(1)) || !except.is_empty())
            {
                self.block("CopyPermanent:modified populate");
                return None;
            }
            // D-782. PumpKeywords applies after creation. The
            // script may omit the duration of a separate grant
            // explicitly stated in the text of the copy spell.
            let timed = match rd.get("PumpDuration") {
                Some("EOT" | "EndOfTurn") if !gains.is_empty() => true,
                Some(duration) => {
                    self.block(format!(
                        "CopyPermanent:keyword duration {}",
                        shape(duration)
                    ));
                    return None;
                }
                None => {
                    rec.head() == Some(("SP", "CopyPermanent"))
                        && rec.get("SubAbility").is_none()
                        && rec.get("PumpKeywords") == Some("Haste")
                        && match count {
                            Some(Amount::Fixed(1)) => {
                                self.oracle_says(". it gains haste until end of turn.")
                            }
                            // D-1124. A separate grant on this group.
                            Some(Amount::X | Amount::Fixed(2..)) => {
                                self.oracle_says(". those tokens gain haste until end of turn.")
                            }
                            _ => false,
                        }
                }
            };
            if timed && !matches!(what, CopyWhat::Obj(ObjRef::Target(_))) {
                self.block("CopyPermanent:temporary grant without target");
                return None;
            }
            let what = if let CopyWhat::Obj(ObjRef::Target(target)) = what
                && rec.get("ValidTgts").is_some()
                && !grave
                && rec.get("WithCountersType").is_some()
            {
                let counters = self.move_with_counters(rd, true)?;
                let [(kind, number)] = counters.as_slice() else {
                    self.block("CopyPermanent:expected one entry counter kind");
                    return None;
                };
                if bonus.is_some() || count != Some(Amount::Fixed(1)) {
                    self.block("CopyPermanent:entry counters require a single token");
                    return None;
                }
                CopyWhat::TargetWithEntryCounters {
                    target,
                    kind: *kind,
                    number: *number,
                }
            } else {
                what
            };
            let grant = timed.then(|| std::mem::take(&mut gains));
            let copy = Effect::CopyPermanent {
                what,
                count: count?,
                except,
                gains,
                tapped,
                attacking,
            };
            let copy = if let Some(filter) = bonus {
                let mut pair = copy.clone();
                let Effect::CopyPermanent {
                    what: CopyWhat::Obj(object),
                    count,
                    ..
                } = &mut pair
                else {
                    unreachable!()
                };
                *count = Amount::Fixed(2);
                Effect::IfElse {
                    test: Condition::Is {
                        what: *object,
                        matches: vec![filter],
                        negated: false,
                    },
                    then: Box::new(pair),
                    otherwise: Box::new(copy),
                }
            } else {
                copy
            };
            let copy = if let Some(keywords) = grant {
                Effect::GrantCreatedTokens {
                    create: Box::new(copy),
                    keywords,
                    until_end_of_turn: true,
                }
            } else {
                copy
            };
            // D-1121. Record all copies after replacement. Only a
            // final battlefield token filter may read this combined
            // note, so the card in exile can never match.
            let copy = if self.memory
                && rec.get("RememberTokens") == Some("True")
                && chain.changed_to_exile
                && chain.noted_at == Some("Exile")
                && matches!(chain.effects.as_slice(), [Effect::Note(first)]
                    if matches!(**first,Effect::Exile{what:ObjRef::Target(0)}))
                && matches!(
                    copy,
                    Effect::CopyPermanent {
                        what: CopyWhat::Obj(ObjRef::Noted),
                        ..
                    }
                )
                && self.excludes_created_tokens(rec).is_some()
            {
                rd.get("RememberTokens");
                Effect::Note(Box::new(copy))
            } else {
                copy
            };
            // "Sacrifice / exile it at the beginning of the next end step": a delayed
            // triggered ability about the tokens just made (CR 603.7c) — they are
            // noted (D-069) and handed to it. Not in a chain that notes other things.
            match rd.get("AtEOT") {
                None => copy,
                // (A token copy returned to a hand is gone: not read.)
                // D-1534. The exiled card supplies copiable values.
                // The delayed trigger tracks the resulting tokens.
                Some("Exile")
                    if self.memory
                        && self.in_trigger
                        && !self.in_effect
                        && !self.in_delayed
                        && self.granting == 0
                        && self.trig.it_is_this
                        && self.trig.it.contains(&"TriggeredAttacker")
                        && chain.changed_to_exile
                        && chain.noted_at == Some("Exile")
                        && chain.targets
                            == [TargetFilter::CardInGraveyard {
                                whose: Who::You,
                                cards: Selector {
                                    types: vec![CardType::Creature],
                                    ..Selector::default()
                                },
                            }]
                        && chain.groups.is_empty()
                        && matches!(chain.effects.as_slice(), [Effect::Note(first)]
                        if matches!(**first,Effect::Exile{what:ObjRef::Target(0)}))
                        && matches!(
                            &copy,
                            Effect::CopyPermanent {
                                what: CopyWhat::Obj(ObjRef::Noted),
                                count: Amount::Fixed(1),
                                tapped: true,
                                attacking: true,
                                ..
                            }
                        )
                        && rec.get("AtEOTCondition").is_some() =>
                {
                    let condition = rd.get("AtEOTCondition")?;
                    let test = self
                        .svar(condition)?
                        .strip_prefix("Count$Compare ")?
                        .strip_suffix(" EQ0.1.0")?;
                    if self.svar(test) != Some("Count$Valid Card.Self+IsRingbearer") {
                        self.block("CopyPermanent:unsupported bearer condition");
                        return None;
                    }
                    require_fields(
                        self.sub(rec.get("SubAbility")?)?,
                        &[("DB", "Cleanup"), ("ClearRemembered", "True")],
                    )?;
                    rd.get("AtEOTDesc");
                    let exile = Effect::If {
                        test: Condition::Compare {
                            amount: Amount::TemptationsAsBearer,
                            cmp: Cmp::Exactly,
                            n: 0,
                        },
                        then: Box::new(Effect::Exile {
                            what: ObjRef::Noted,
                        }),
                    };
                    let delay = self.next_step_for(
                        TriggerStep::EndStep,
                        Who::Any,
                        ObjRef::Noted,
                        true,
                        exile,
                    );
                    Effect::Seq(vec![Effect::Note(Box::new(copy)), delay])
                }
                Some(what) if !self.memory && at_eot(what).is_some_and(|(a, ..)| a != "Hand") => {
                    let (action, step, whose) = at_eot(what).expect("checked");
                    self.at_end_of_turn(copy, action, step, whose)
                }
                Some(what) => {
                    self.block(format!("CopyPermanent:AtEOT {what}"));
                    return None;
                }
            }
        };
        Some(out)
    }

    pub(super) fn clone_effect(
        &mut self,
        rd: &Rd<'a>,
        chain: &mut Chain,
        triggered: bool,
        root: bool,
    ) -> Option<Effect> {
        let rec = rd.rec;
        let kind = rec.head()?.0;
        let out = {
            let until_end_of_turn = self.copy_duration(rd)?;
            // CR 603.5, 603.6c, 707.9a. The two optional markers
            // describe one choice. The new graveyard object, not the
            // departing permanent, supplies values for that choice.
            if self.trig.graveyard_card && rec.get("Defined") == Some("TriggeredCardLKICopy") {
                if !(root
                    && triggered
                    && self.in_trigger
                    && self.permanent()
                    && !self.in_delayed
                    && !self.in_spell
                    && !self.in_effect
                    && self.granting == 0
                    && self.optional_trigger
                    && kind == "DB"
                    && !until_end_of_turn
                    && rec.get("SubAbility").is_none()
                    && rd.get("Optional") == Some("True")
                    && rd.get("GainThisAbility") == Some("True")
                    && rd.get("AddSVars").is_some_and(|name| {
                        self.records.iter().any(|(n, r)| n == name && r == rec)
                            && self.face.triggers.iter().any(|t| {
                                t.get("Execute") == Some(name)
                                    && t.get("OptionalDecider") == Some("You")
                            })
                    }))
                {
                    self.block("Clone:unsupported graveyard arrival");
                    return None;
                }
                rd.get("Defined");
                return Some(Effect::BecomeCopy {
                    recipient: None,
                    what: ObjRef::TriggeringCard,
                    except: self.copy_except(rd)?,
                    keep_ability: true,
                    until_end_of_turn: false,
                });
            }
            let grave = match rec.get("TgtZone") {
                Some("Graveyard")
                    if (rec.get("ValidTgts") == Some("Permanent.YouOwn") && until_end_of_turn)
                        || matches!(
                            rec.get("ValidTgts"),
                            Some("Creature.YouOwn+cmcEQX" | "Permanent.YouOwn+cmcEQX")
                        ) =>
                {
                    rd.get("TgtZone");
                    true
                }
                _ => false,
            };
            let slot = if root
                && kind == "AB"
                && !triggered
                && self.has_x_cost
                && self.svar("X") == Some("Count$xPaid")
                && matches!(rd.rec.get("Cost"), Some("X T" | "X"))
                && rd
                    .rec
                    .get("ValidTgts")
                    .is_some_and(|v| v.split('+').any(|p| p == "cmcEQX"))
                && rd.rec.get("SubAbility").is_none()
            {
                let slot = self.resolving_filter(|tx| tx.target(rd, chain, grave))?;
                let selector = match chain.targets.as_slice() {
                    [TargetFilter::Permanent(v)] if v.len() == 1 => v.first(),
                    [
                        TargetFilter::CardInGraveyard {
                            cards,
                            whose: Who::You,
                        },
                    ] => Some(cards),
                    _ => None,
                };
                let legal = selector.is_some_and(|s| {
                    s.one_of.is_empty()
                        && s.mana_value_at_most.is_none()
                        && s.mana_value_min.is_none()
                        && s.mana_value_max.is_none()
                        && matches!(
                            s.mana_value_test.as_deref(),
                            Some(card_model::ManaValueTest::Exactly(Amount::X))
                        )
                });
                if !legal || slot != 0 || !chain.groups.is_empty() || chain.fresh_group.is_some() {
                    self.block("Clone:need one permanent of mana value X");
                    return None;
                }
                Some(slot)
            } else {
                self.target(rd, chain, grave)
            };
            let what = match slot {
                Some(slot) => ObjRef::Target(slot),
                None => match rd.rec.get("Defined") {
                    None => {
                        self.block("Clone:copies nothing named");
                        return None;
                    }
                    Some(_) => self.object(rd, chain, triggered)?,
                },
            };
            if what == ObjRef::This {
                self.block("Clone:a copy of itself");
                return None;
            }
            // CR 707.9a. The retained ability is the activation
            // or trigger currently resolving, including its follow-up.
            let targeted_trigger = triggered
                && kind == "DB"
                && matches!(what, ObjRef::Target(0))
                && self.in_trigger
                && self.permanent()
                && !self.in_delayed
                && chain.targets.len() == 1
                && rd.rec.get("ValidTgts").is_some()
                && !grave;
            // CR 608.2c, 707.9a (2026-11-06). Only the final
            // instruction is optional. Preserve the whole trigger as
            // a copiable exception, including the two earlier effects.
            if !root
                && triggered
                && self.in_trigger
                && self.permanent()
                && !self.in_delayed
                && !self.in_spell
                && !self.optional_trigger
                && !grave
                && !until_end_of_turn
                && kind == "DB"
                && what == ObjRef::Target(0)
                && rec.get("Defined") == Some("Targeted")
                && rec.get("GainThisAbility") == Some("True")
                && rec.get("Optional") == Some("True")
                && rec.get("SubAbility").is_none()
                && matches!(
                    chain.targets.as_slice(),
                    [TargetFilter::Creature | TargetFilter::Permanent(_)]
                )
                && chain.groups.is_empty()
                && matches!(
                    chain.effects.as_slice(),
                    [
                        Effect::PutCounters {
                            what: ObjRef::This,
                            ..
                        },
                        Effect::Tap {
                            what: ObjRef::Target(0)
                        }
                    ]
                )
            {
                rd.get("GainThisAbility");
                rd.get("Optional");
                let names = rd
                    .get("AddSVars")?
                    .split(',')
                    .map(str::trim)
                    .collect::<Vec<_>>();
                let [first, tap, copy] = names.as_slice() else {
                    self.block("Clone:incomplete retained instruction list");
                    return None;
                };
                let linked =
                    |name: &str| self.records.iter().find(|(n, _)| n == name).map(|(_, r)| r);
                if !self
                    .face
                    .triggers
                    .iter()
                    .any(|t| t.get("Execute") == Some(*first))
                    || !linked(first).is_some_and(|r| {
                        r.head() == Some(("DB", "PutCounter")) && r.get("SubAbility") == Some(*tap)
                    })
                    || !linked(tap).is_some_and(|r| {
                        r.head() == Some(("DB", "Tap")) && r.get("SubAbility") == Some(*copy)
                    })
                    || linked(copy) != Some(rec)
                {
                    self.block("Clone:unbound retained instruction");
                    return None;
                }
                return Some(Effect::May(Box::new(Effect::BecomeCopy {
                    recipient: None,
                    what,
                    except: self.copy_except(rd)?,
                    keep_ability: true,
                    until_end_of_turn: false,
                })));
            }
            let keep_ability = match rd.get("GainThisAbility") {
                None => false,
                Some("True")
                    if root
                        && !self.in_spell
                        && (targeted_trigger
                            || (kind == "AB"
                                && !triggered
                                && matches!(what, ObjRef::Target(_)))
                            || (triggered
                                && rd.rec.get("Defined") == Some("TriggeredCardLKICopy")
                                && what == ObjRef::Triggering
                                && (self.trig.entered
                                    || self.trig.left && !self.trig.left_graveyard))) =>
                {
                    true
                }
                Some(_) => {
                    self.block("Clone:unsupported retained ability");
                    return None;
                }
            };
            if targeted_trigger && keep_ability {
                if !matches!(rd.get("CloneTarget"), None | Some("Self")) {
                    self.block("Clone:unsupported recipient");
                    return None;
                }
                // D-2825. With additional triggers, copy_except
                // verifies the exact variables used by their own bodies.
                if rd.rec.get("AddTriggers").is_none()
                    && let Some(vars) = rd.get("AddSVars")
                    && !vars.split(',').map(str::trim).all(|n| {
                        self.records.iter().any(|(name, r)| name == n && r == rec)
                            || rec.get("SubAbility") == Some(n)
                    })
                {
                    self.block("Clone:unsupported retained variable");
                    return None;
                }
            }
            let copy = Effect::BecomeCopy {
                recipient: None,
                what,
                except: self.copy_except(rd)?,
                keep_ability,
                until_end_of_turn,
            };
            match rd.get("Optional") {
                None => copy,
                Some("True")
                    if root
                        && triggered
                        && self.in_trigger
                        && self.permanent()
                        && !self.in_delayed
                        && !self.optional_trigger
                        && !self.in_spell
                        && kind == "DB"
                        && rec.get("Defined") == Some("TriggeredCardLKICopy")
                        && what == ObjRef::Triggering
                        && rec.get("SubAbility").is_none()
                        && until_end_of_turn
                        && !keep_ability =>
                {
                    Effect::May(Box::new(copy))
                }
                _ => {
                    self.block("Clone:unsupported optional copy");
                    return None;
                }
            }
        };
        Some(out)
    }
}
