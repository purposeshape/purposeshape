//! Every sequence of the moves a walk offers: each sequence named by the
//! choice it makes among the moves offered at each step, and the sequences
//! walked in order of their choices.

/// Plays every sequence by `played`, until the first error. `played`
/// plays, from a fresh start, the sequence `choices` picks, extended by the
/// first move offered at each later step until the walk's length or until
/// none is offered, and gives how many moves were offered at each step it
/// played.
pub fn every_sequence<E>(
    mut played: impl FnMut(&[usize]) -> Result<Vec<usize>, E>,
) -> Result<(), E> {
    let mut choices: Vec<usize> = Vec::new();
    loop {
        let offered = played(&choices)?;
        choices.resize(offered.len(), 0);
        while let Some(last) = choices.pop() {
            if last + 1 < offered[choices.len()] {
                choices.push(last + 1);
                break;
            }
        }
        if choices.is_empty() {
            return Ok(());
        }
    }
}
