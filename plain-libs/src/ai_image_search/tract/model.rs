use super::infer::InferenceFact;
use super::onnx::{self, proto::GraphProto};
use super::ops::Op;
use super::plan::Plan;
use super::tensor::{Tensor, array};
use crate::ai_image_search::{Input, Values};
use std::path::Path;

pub(super) struct Model {
    graph: Graph,
    input_order: Vec<usize>,
}

pub(super) struct Graph {
    steps: Vec<Step>,
    outputs: Vec<usize>,
    constants: Vec<(usize, Tensor)>,
    facts: Vec<InferenceFact>,
    inputs: Vec<usize>,
}

struct Step {
    op: Op,
    inputs: Vec<Option<usize>>,
    outputs: Vec<Option<usize>>,
    release: Vec<usize>,
}

impl Model {
    pub(super) fn open(path: &Path, inputs: &[Input<'_>], output: &str) -> Result<Self, String> {
        let model = onnx::read(path)?;
        let graph = model.graph.ok_or("ONNX model has no graph")?;
        let bindings = graph.bind(inputs, output)?;
        let context =
            onnx::ParsingContext::new(&model.functions, &model.opset_import, &bindings.symbols);
        let input_names = bindings
            .input_order
            .iter()
            .map(|&i| inputs[i].name.to_owned())
            .collect();
        let graph = Graph::compile(graph, &[bindings.output], &context, input_names)?;
        Ok(Self {
            graph,
            input_order: bindings.input_order,
        })
    }

    pub(super) fn run(&self, inputs: &mut [Input<'_>]) -> Result<Tensor, String> {
        let feeds = self.feeds(inputs)?;
        self.graph
            .eval(feeds)?
            .pop()
            .ok_or_else(|| "Missing encoder output".into())
    }

    fn feeds(&self, inputs: &mut [Input<'_>]) -> Result<Vec<Option<Tensor>>, String> {
        self.input_order
            .iter()
            .map(|&index| {
                let input = &mut inputs[index];
                let shape = input
                    .shape
                    .iter()
                    .map(|&n| usize::try_from(n).map_err(|e| e.to_string()))
                    .collect::<Result<Vec<_>, _>>()?;
                Ok(Some(match &mut input.values {
                    Values::Float(v) => Tensor::F32(array(&shape, std::mem::take(v))?),
                    Values::Integer(v) => Tensor::I64(array(&shape, std::mem::take(v))?),
                }))
            })
            .collect()
    }

    pub(super) fn run_images(&self, inputs: &mut [Input<'_>]) -> Result<Vec<Tensor>, String> {
        let feeds = inputs
            .iter_mut()
            .map(|input| self.feeds(std::slice::from_mut(input)))
            .collect::<Result<Vec<_>, _>>()?;
        self.graph
            .eval_many(feeds)?
            .into_iter()
            .map(|mut outputs| outputs.pop().ok_or_else(|| "Missing encoder output".into()))
            .collect()
    }
}

impl Graph {
    pub(super) fn body(graph: GraphProto, context: &onnx::ParsingContext) -> Result<Self, String> {
        let inputs = graph.input.iter().map(|i| i.name.clone()).collect();
        let outputs = (0..graph.output.len()).collect::<Vec<_>>();
        Self::compile(graph, &outputs, context, inputs)
    }

    fn compile(
        mut graph: GraphProto,
        outputs: &[usize],
        context: &onnx::ParsingContext,
        input_names: Vec<String>,
    ) -> Result<Self, String> {
        let mut ops = Vec::with_capacity(graph.node.len());
        for node in &mut graph.node {
            ops.push(context.op(node)?);
        }
        super::layer_norm::detect(&mut graph, &mut ops, &input_names);
        let mut plan = Plan::for_outputs(&graph, outputs)?;
        let mut facts: Vec<_> = (0..plan.names.len())
            .map(|_| InferenceFact::default())
            .collect();
        for declared in graph
            .input
            .iter()
            .chain(&graph.value_info)
            .chain(&graph.output)
        {
            if let Some(outlet) = plan.names.get(&declared.name) {
                let mut fact = InferenceFact::declared(declared);
                fact.set_symbols(context.symbols);
                facts[outlet.slot].unify(fact)?;
            }
        }
        let input_slots = input_names
            .iter()
            .map(|name| plan.names[name].slot)
            .collect();
        let mut live = vec![false; plan.names.len()];
        let mut projection_only = vec![true; plan.names.len()];
        for &output in &plan.outputs {
            live[output] = true;
            projection_only[output] = false;
        }
        let mut ops: Vec<_> = ops.into_iter().map(Some).collect();
        let mut steps = Vec::with_capacity(plan.order.len());
        for (&node, release) in plan.order.iter().zip(plan.release) {
            let wiring = &mut plan.nodes[node];
            let op = ops[node].take().unwrap();
            let matmul =
                matches!(op, Op::MatMul) && matches!(wiring.inputs.as_slice(), [Some(_), Some(_)]);
            let inputs = wiring
                .inputs
                .iter()
                .enumerate()
                .map(|(index, input)| {
                    input.map(|v| {
                        projection_only[v.slot] &= matmul && index == 1;
                        live[v.slot] = true;
                        v.slot
                    })
                })
                .collect();
            steps.push(Step {
                op,
                inputs,
                outputs: std::mem::take(&mut wiring.outputs),
                release,
            });
        }
        let retained_slot = |name: &str| {
            let slot = plan.names[name].slot;
            (live[slot] && !input_names.iter().any(|input| input == name)).then_some(slot)
        };
        let mut constants = Vec::new();
        let mut weights = vec![None; plan.names.len()];
        let mut record = |slot: usize, tensor: Tensor| -> Result<(), String> {
            facts[slot].unify(InferenceFact::from_tensor(&tensor))?;
            if projection_only[slot]
                && let Tensor::F16(b) = &tensor
                && b.ndim() == 2
                && b.len() != 0
            {
                weights[slot] = Some(super::matmul::Projection::new(b)?);
            } else {
                constants.push((slot, tensor));
            }
            Ok(())
        };
        for tensor in graph.initializer {
            if let Some(slot) = retained_slot(&tensor.name) {
                record(slot, Tensor::from_proto(tensor)?)?;
            }
        }
        for sparse in graph.sparse_initializer {
            let name = &sparse
                .values
                .as_ref()
                .ok_or("Missing sparse tensor values")?
                .name;
            if let Some(slot) = retained_slot(name) {
                record(slot, Tensor::from_sparse(sparse)?)?;
            }
        }
        for step in &mut steps {
            if let [Some(_), Some(rhs)] = step.inputs.as_slice()
                && let Some(weight) = &weights[*rhs]
            {
                step.op = Op::HalfProjection(weight.clone());
                step.inputs.truncate(1);
            }
            for (index, slot) in step.outputs.iter().enumerate() {
                if let Some(slot) = slot
                    && let Some(inferred) = step.op.output_fact(&step.inputs, &facts, index)
                {
                    facts[*slot].unify(inferred)?;
                }
            }
        }
        Ok(Self {
            steps,
            outputs: plan.outputs,
            constants,
            facts,
            inputs: input_slots,
        })
    }

    pub(super) fn output_fact(&self, index: usize) -> Option<&InferenceFact> {
        self.outputs.get(index).map(|&slot| &self.facts[slot])
    }

    pub(super) fn eval(&self, inputs: Vec<Option<Tensor>>) -> Result<Vec<Tensor>, String> {
        if inputs.len() != self.inputs.len() {
            return Err("Unexpected ONNX graph input count".into());
        }
        let mut values = vec![None; self.facts.len()];
        for (slot, tensor) in &self.constants {
            values[*slot] = Some(tensor.clone());
        }
        for (&slot, tensor) in self.inputs.iter().zip(inputs) {
            if let Some(tensor) = tensor {
                self.facts[slot].check(tensor.dtype() as i32, tensor.shape())?;
                values[slot] = Some(tensor);
            }
        }
        for (index, step) in self.steps.iter().enumerate() {
            let outputs = {
                let inputs = step
                    .inputs
                    .iter()
                    .map(|slot| slot.and_then(|i| values[i].as_ref()))
                    .collect::<smallvec::SmallVec<[_; 4]>>();
                step.op.eval(&inputs)
            }
            .map_err(|e| format!("ONNX node {index}: {e}"))?;
            if outputs.len() != step.outputs.len() {
                return Err(format!("Invalid output count at ONNX node {index}"));
            }
            for (slot, tensor) in step.outputs.iter().zip(outputs) {
                if let Some(slot) = slot {
                    self.facts[*slot].check(tensor.dtype() as i32, tensor.shape())?;
                    values[*slot] = Some(tensor);
                }
            }
            for &slot in &step.release {
                values[slot] = None;
            }
        }
        self.outputs
            .iter()
            .map(|&slot| {
                values[slot]
                    .clone()
                    .ok_or_else(|| "Missing ONNX graph output".into())
            })
            .collect()
    }

    fn eval_many(&self, mut feeds: Vec<Vec<Option<Tensor>>>) -> Result<Vec<Vec<Tensor>>, String> {
        let run = |chunk: &mut [Vec<Option<Tensor>>]| {
            chunk
                .iter_mut()
                .map(|feed| self.eval(std::mem::take(feed)))
                .collect::<Result<Vec<_>, _>>()
        };
        if feeds.len() <= 1 {
            return run(&mut feeds);
        }
        let workers = std::thread::available_parallelism().map_or(1, usize::from);
        let size = feeds.len().div_ceil(workers);
        let (first, rest) = feeds.split_at_mut(size);
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for chunk in rest.chunks_mut(size) {
                handles.push(
                    std::thread::Builder::new()
                        .spawn_scoped(scope, || run(chunk))
                        .map_err(|e| e.to_string())?,
                );
            }
            let mut results = run(first)?;
            for handle in handles {
                results.extend(
                    handle
                        .join()
                        .map_err(|_| "Image inference worker panicked")??,
                );
            }
            Ok(results)
        })
    }
}

#[cfg(test)]
#[path = "../../../../tests/plain-libs/unit/ai_image_search/tract/model.rs"]
mod tests;
