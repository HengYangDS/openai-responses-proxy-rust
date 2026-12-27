//! Pure retry and recovery decisions for one upstream attempt.

use super::exchange::MAX_ATTEMPTS;
use super::exchange_state::Exchange;

/// The protocol disposition of an upstream failure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Disposition {
    None,
    Capacity,
    Full,
    Other,
}

impl Disposition {
    pub(super) fn from_code(code: &str) -> Self {
        match code {
            "" => Self::None,
            "capacity" => Self::Capacity,
            "full" => Self::Full,
            _ => Self::Other,
        }
    }
}

/// Recovery attempts that declined during the current error.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) struct Declined {
    pub(super) provider_bound: bool,
    pub(super) input_variant: bool,
    pub(super) response_failed: bool,
}

/// The exchange state the retry and recovery ladder reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct DecisionState {
    pub(super) attempt: i64,
    pub(super) response_failed_stages: i64,
    pub(super) used_capacity_recovery: bool,
    pub(super) used_input_variant_dialogue: bool,
    pub(super) declined: Declined,
}

impl DecisionState {
    pub(super) fn of(exchange: &Exchange, attempt: i64) -> Self {
        Self {
            attempt,
            response_failed_stages: exchange.response_failed_stages,
            used_capacity_recovery: exchange.used_capacity_recovery,
            used_input_variant_dialogue: exchange.used_input_variant_dialogue,
            declined: Declined::default(),
        }
    }

    pub(super) fn decline(&mut self, recovery: Decline) {
        match recovery {
            Decline::ProviderBound => self.declined.provider_bound = true,
            Decline::InputVariant => self.declined.input_variant = true,
            Decline::ResponseFailed => self.declined.response_failed = true,
        }
    }
}

/// The recovery attempt that declined and must not be chosen again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Decline {
    ProviderBound,
    InputVariant,
    ResponseFailed,
}

/// What the attempt produced, reduced to the facts the ladder reads.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum AttemptOutcome {
    Http {
        status_code: i64,
        disposition: Disposition,
        exact: bool,
        provider_bound: bool,
    },
    Transport {
        outcome_unknown: bool,
    },
}

/// The next step for one attempt outcome.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Action {
    ProviderBound,
    Capacity,
    CapacityRejected,
    InputVariantExhausted,
    InputVariant,
    ResponseFailed,
    ResponseFailedExhausted,
    Retry { backoff_index: i64 },
    HttpTerminal,
    OutcomeUnknown,
    RecoveryTransportError,
    TransportExhausted,
}

fn transient_retries_used(state: &DecisionState) -> i64 {
    state.attempt - state.response_failed_stages
}

/// Decide the next action from the current state and attempt outcome.
pub(super) fn decide(state: &DecisionState, outcome: AttemptOutcome) -> Action {
    match outcome {
        AttemptOutcome::Http {
            status_code,
            disposition,
            exact,
            provider_bound,
        } => {
            if provider_bound
                && !state.used_input_variant_dialogue
                && !state.declined.provider_bound
            {
                return Action::ProviderBound;
            }
            if state.used_capacity_recovery {
                return Action::CapacityRejected;
            }
            if disposition == Disposition::Capacity {
                return Action::Capacity;
            }
            if state.used_input_variant_dialogue {
                return Action::InputVariantExhausted;
            }
            if exact && !state.declined.input_variant {
                return Action::InputVariant;
            }
            if status_code == 400 && disposition == Disposition::Full {
                if state.declined.response_failed {
                    return Action::ResponseFailedExhausted;
                }
                return Action::ResponseFailed;
            }
            let used = transient_retries_used(state);
            if disposition != Disposition::None && status_code != 400 && used < MAX_ATTEMPTS - 1 {
                return Action::Retry {
                    backoff_index: used,
                };
            }
            Action::HttpTerminal
        }
        AttemptOutcome::Transport { outcome_unknown } => {
            if outcome_unknown {
                return Action::OutcomeUnknown;
            }
            if state.used_capacity_recovery || state.used_input_variant_dialogue {
                return Action::RecoveryTransportError;
            }
            let used = transient_retries_used(state);
            if used < MAX_ATTEMPTS - 1 {
                return Action::Retry {
                    backoff_index: used,
                };
            }
            Action::TransportExhausted
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(attempt: i64, stages: i64) -> DecisionState {
        DecisionState {
            attempt,
            response_failed_stages: stages,
            used_capacity_recovery: false,
            used_input_variant_dialogue: false,
            declined: Declined::default(),
        }
    }

    fn http(
        status_code: i64,
        disposition: Disposition,
        exact: bool,
        provider_bound: bool,
    ) -> AttemptOutcome {
        AttemptOutcome::Http {
            status_code,
            disposition,
            exact,
            provider_bound,
        }
    }

    #[test]
    fn disposition_parses_the_protocol_codes() {
        assert_eq!(Disposition::from_code(""), Disposition::None);
        assert_eq!(Disposition::from_code("capacity"), Disposition::Capacity);
        assert_eq!(Disposition::from_code("full"), Disposition::Full);
        assert_eq!(Disposition::from_code("other"), Disposition::Other);
    }

    #[test]
    fn provider_bound_degradation_runs_before_capacity_recovery() {
        let mut s = state(0, 0);
        let outcome = http(400, Disposition::Capacity, false, true);
        assert_eq!(decide(&s, outcome), Action::ProviderBound);
        s.used_capacity_recovery = true;
        assert_eq!(decide(&s, outcome), Action::ProviderBound);
        s.decline(Decline::ProviderBound);
        assert_eq!(decide(&s, outcome), Action::CapacityRejected);
        let mut free = state(0, 0);
        assert_eq!(decide(&free, outcome), Action::ProviderBound);
        free.decline(Decline::ProviderBound);
        assert_eq!(decide(&free, outcome), Action::Capacity);
        let mut plain = state(0, 0);
        assert_eq!(
            decide(&plain, http(400, Disposition::None, false, true)),
            Action::ProviderBound
        );
        plain.decline(Decline::ProviderBound);
        assert_eq!(
            decide(&plain, http(400, Disposition::None, false, true)),
            Action::HttpTerminal
        );
    }

    #[test]
    fn provider_bound_degradation_is_skipped_after_input_variant_recovery() {
        let mut s = state(0, 0);
        s.used_input_variant_dialogue = true;
        assert_eq!(
            decide(&s, http(400, Disposition::None, false, true)),
            Action::InputVariantExhausted
        );
    }

    #[test]
    fn capacity_recovery_order_and_terminal_paths() {
        let outcome = http(400, Disposition::Capacity, false, false);
        assert_eq!(decide(&state(0, 0), outcome), Action::Capacity);
        let mut used = state(0, 0);
        used.used_capacity_recovery = true;
        assert_eq!(decide(&used, outcome), Action::CapacityRejected);
        assert_eq!(
            decide(&used, http(503, Disposition::Full, false, false)),
            Action::CapacityRejected
        );
    }

    #[test]
    fn exact_validation_recovery_falls_through_to_terminal() {
        let mut s = state(0, 0);
        let outcome = http(400, Disposition::None, true, false);
        assert_eq!(decide(&s, outcome), Action::InputVariant);
        s.decline(Decline::InputVariant);
        assert_eq!(decide(&s, outcome), Action::HttpTerminal);
    }

    #[test]
    fn response_failed_recovery_falls_through_to_exhaustion() {
        let mut s = state(0, 0);
        let outcome = http(400, Disposition::Full, false, false);
        assert_eq!(decide(&s, outcome), Action::ResponseFailed);
        s.decline(Decline::ResponseFailed);
        assert_eq!(decide(&s, outcome), Action::ResponseFailedExhausted);
    }

    #[test]
    fn exact_recovery_precedes_response_failed_recovery() {
        let mut s = state(0, 0);
        let outcome = http(400, Disposition::Full, true, false);
        assert_eq!(decide(&s, outcome), Action::InputVariant);
        s.decline(Decline::InputVariant);
        assert_eq!(decide(&s, outcome), Action::ResponseFailed);
        s.decline(Decline::ResponseFailed);
        assert_eq!(decide(&s, outcome), Action::ResponseFailedExhausted);
    }

    #[test]
    fn transient_retries_respect_the_attempt_budget() {
        let outcome = http(503, Disposition::Full, false, false);
        assert_eq!(
            decide(&state(0, 0), outcome),
            Action::Retry { backoff_index: 0 }
        );
        assert_eq!(
            decide(&state(2, 0), outcome),
            Action::Retry { backoff_index: 2 }
        );
        assert_eq!(decide(&state(3, 0), outcome), Action::HttpTerminal);
        assert_eq!(
            decide(&state(3, 1), outcome),
            Action::Retry { backoff_index: 2 }
        );
        assert_eq!(decide(&state(4, 1), outcome), Action::HttpTerminal);
    }

    #[test]
    fn non_retryable_http_errors_go_terminal() {
        assert_eq!(
            decide(&state(0, 0), http(400, Disposition::None, false, false)),
            Action::HttpTerminal
        );
        assert_eq!(
            decide(&state(0, 0), http(503, Disposition::None, false, false)),
            Action::HttpTerminal
        );
        assert_eq!(
            decide(&state(0, 0), http(503, Disposition::Other, false, false)),
            Action::Retry { backoff_index: 0 }
        );
        assert_eq!(
            decide(&state(0, 0), http(400, Disposition::Full, false, false)),
            Action::ResponseFailed
        );
    }

    #[test]
    fn transport_outcomes_choose_unknown_recovery_or_retry() {
        let unknown = AttemptOutcome::Transport {
            outcome_unknown: true,
        };
        let other = AttemptOutcome::Transport {
            outcome_unknown: false,
        };
        assert_eq!(decide(&state(0, 0), unknown), Action::OutcomeUnknown);
        let mut capacity = state(0, 0);
        capacity.used_capacity_recovery = true;
        assert_eq!(decide(&capacity, unknown), Action::OutcomeUnknown);
        assert_eq!(decide(&capacity, other), Action::RecoveryTransportError);
        let mut variant = state(0, 0);
        variant.used_input_variant_dialogue = true;
        assert_eq!(decide(&variant, other), Action::RecoveryTransportError);
        assert_eq!(
            decide(&state(0, 0), other),
            Action::Retry { backoff_index: 0 }
        );
        assert_eq!(decide(&state(3, 0), other), Action::TransportExhausted);
        assert_eq!(
            decide(&state(3, 1), other),
            Action::Retry { backoff_index: 2 }
        );
        assert_eq!(decide(&state(4, 1), other), Action::TransportExhausted);
    }
}
