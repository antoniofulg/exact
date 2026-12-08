use crate::{MutationMode, MutationsId, ParamsId, Plan, PlanError, TypeKind, TypesId};

impl Plan {
    pub(crate) fn validate_mutations(&self) -> Result<(), PlanError> {
        for (i, row) in self.mutations.iter().enumerate() {
            self.validate_mutation_slot(MutationsId(i as u32))?;
            let bad = |field| PlanError::BadReference {
                table: "mutations",
                row: i as u32,
                field,
            };
            let Some(then) = row.then else {
                if row.then_reply {
                    return Err(bad("then_reply"));
                }
                continue;
            };
            if row.mode == MutationMode::Parallel {
                return Err(bad("then"));
            }
            let params = self.action(then).params;
            if params.len.checked_sub(u32::from(row.then_reply)) != Some(row.then_args.len) {
                return Err(bad("then"));
            }
            if row.then_reply
                && !self.same_reply_type(
                    self.param(ParamsId(params.start + row.then_args.len)).ty,
                    row.ty,
                )
            {
                return Err(bad("then_reply"));
            }
        }
        Ok(())
    }

    fn same_reply_type(&self, mut a: TypesId, mut b: TypesId) -> bool {
        // Enums compare by their ordered members, even when one has a name.
        // The table bounds descent through list and option types in a decoded plan.
        for _ in 0..self.types.len() {
            if a == b {
                return true;
            }
            let (left, right) = (self.type_(a), self.type_(b));
            match (left.kind, right.kind) {
                (TypeKind::String, TypeKind::String) => {
                    let members = |row: &crate::TypesRow| {
                        row.fields.iter().map(|id| self.str(self.field(id).name))
                    };
                    return members(left).eq(members(right));
                }
                (TypeKind::Option, TypeKind::Option) | (TypeKind::List, TypeKind::List) => {
                    let (Some(left), Some(right)) = (left.elem, right.elem) else {
                        return false;
                    };
                    (a, b) = (left, right);
                }
                _ => return false,
            }
        }
        false
    }

    /// Validate the slot relation a mutation assignment relies on at runtime.
    pub fn validate_mutation_slot(&self, mutation: MutationsId) -> Result<(), PlanError> {
        let row = self.mutation(mutation);
        let slot = self.slot(row.slot);
        if slot.owner != row.owner {
            return Err(PlanError::MutationSlotOwned {
                mutation: mutation.0,
                slot: row.slot.0,
            });
        }
        let slot_ty = self.type_(slot.ty);
        if slot_ty.kind != TypeKind::Option || slot_ty.elem != Some(row.ty) {
            return Err(PlanError::MutationSlotType {
                mutation: mutation.0,
                slot: row.slot.0,
            });
        }
        Ok(())
    }
}
