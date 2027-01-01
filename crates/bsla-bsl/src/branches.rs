use crate::Directive;

/// Track the state before a branch and merge results from all source branches.
pub(crate) struct BranchState<T> {
    pub current: T,
    frames: Vec<Frame<T>>,
}

struct Frame<T> {
    entry: T,
    exits: Option<T>,
    has_else: bool,
}

impl<T: Clone> BranchState<T> {
    pub fn new(current: T) -> Self {
        Self {
            current,
            frames: Vec::new(),
        }
    }

    pub fn directive(&mut self, directive: Directive, merge: impl Fn(&mut T, &T)) {
        match directive {
            Directive::If => self.frames.push(Frame {
                entry: self.current.clone(),
                exits: None,
                has_else: false,
            }),
            Directive::ElsIf | Directive::Else => {
                if let Some(frame) = self.frames.last_mut() {
                    if let Some(exits) = &mut frame.exits {
                        merge(exits, &self.current);
                    } else {
                        frame.exits = Some(self.current.clone());
                    }
                    self.current = frame.entry.clone();
                    frame.has_else |= directive == Directive::Else;
                }
            }
            Directive::EndIf => {
                if let Some(frame) = self.frames.pop() {
                    if let Some(exits) = frame.exits {
                        merge(&mut self.current, &exits);
                    }
                    if !frame.has_else {
                        merge(&mut self.current, &frame.entry);
                    }
                }
            }
            _ => {}
        }
    }
}
