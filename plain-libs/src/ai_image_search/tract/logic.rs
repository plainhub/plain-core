use super::{
    math::multi_broadcast,
    tensor::{Tensor, dispatch},
};
use crate::binary16::to_f32;

#[derive(Clone, Copy)]
pub(super) enum Comparison {
    Equal,
    Less,
    Greater,
    LessEqual,
    GreaterEqual,
}

impl Comparison {
    fn test<T: PartialOrd>(self, left: &T, right: &T) -> bool {
        match self {
            Self::Equal => left == right,
            Self::Less => left < right,
            Self::Greater => left > right,
            Self::LessEqual => left <= right,
            Self::GreaterEqual => left >= right,
        }
    }
    pub fn eval(self, left: &Tensor, right: &Tensor) -> Result<Tensor, String> {
        let shape = multi_broadcast(&[left.shape(), right.shape()])?;
        if let (Tensor::F16(a), Tensor::F16(b)) = (left, right) {
            let a = a.broadcast(&shape)?;
            let b = b.broadcast(&shape)?;
            return Ok(Tensor::Bool(
                a.zip(&b, |&x, &y| self.test(&to_f32(x), &to_f32(y)))?,
            ));
        }
        if !matches!(self, Self::Equal) && matches!(left, Tensor::Bool(_) | Tensor::String(_)) {
            return Err("Expected numeric comparison inputs".into());
        }
        dispatch!(left, |a, Kind| {
            let Kind(b) = right else {
                return Err("ONNX comparison input types must match".into());
            };
            let a = a.broadcast(&shape)?;
            let b = b.broadcast(&shape)?;
            Ok(Tensor::Bool(a.zip(&b, |x, y| self.test(x, y))?))
        })
    }
}

pub(super) enum Logic {
    And,
    Or,
    Xor,
}

impl Logic {
    pub fn eval(&self, left: &Tensor, right: &Tensor) -> Result<Tensor, String> {
        let (Tensor::Bool(a), Tensor::Bool(b)) = (left, right) else {
            return Err("Expected boolean ONNX inputs".into());
        };
        let shape = multi_broadcast(&[a.shape(), b.shape()])?;
        let left = a.broadcast(&shape)?;
        let right = b.broadcast(&shape)?;
        Ok(Tensor::Bool(left.zip(&right, |&x, &y| match self {
            Self::And => x && y,
            Self::Or => x || y,
            Self::Xor => x ^ y,
        })?))
    }
}

pub(super) fn select(condition: &Tensor, yes: &Tensor, no: &Tensor) -> Result<Tensor, String> {
    let Tensor::Bool(condition) = condition else {
        return Err("Expected a boolean Where condition".into());
    };
    let shape = multi_broadcast(&[condition.shape(), yes.shape(), no.shape()])?;
    let condition = condition.broadcast(&shape)?;
    dispatch!(yes, |a, Kind| {
        let Kind(b) = no else {
            return Err("Where value types must match".into());
        };
        let a = a.broadcast(&shape)?;
        let b = b.broadcast(&shape)?;
        let data = condition
            .iter()
            .zip(a.iter())
            .zip(b.iter())
            .map(|((&keep, x), y)| if keep { x.clone() } else { y.clone() })
            .collect();
        super::tensor::array(&shape, data).map(Kind)
    })
}
