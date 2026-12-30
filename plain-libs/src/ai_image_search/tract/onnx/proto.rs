use super::wire::{Field, Input, Message};
use bytes::Bytes;

macro_rules! message {
    ($name:ident { $($tag:literal => $field:ident: $ty:ty,)* }) => {
        #[derive(Clone, Debug, Default)]
        pub struct $name { $(pub $field: $ty,)* }

        impl Message for $name {
            fn merge(&mut self, input: &mut Input<'_>) -> Result<(), String> {
                while let Some((tag, wire)) = input.key()? {
                    match tag {
                        $($tag => self.$field.read(input, wire).map_err(|e| {
                            format!("{}.{}: {e}", stringify!($name), stringify!($field))
                        })?,)*
                        _ => input.skip(tag, wire)?,
                    }
                }
                Ok(())
            }
        }
    };
}

message! { AttributeProto {
    1 => name: String,
    21 => ref_attr_name: String,
    20 => r#type: i32,
    2 => f: f32,
    3 => i: i64,
    4 => s: Vec<u8>,
    5 => t: Option<TensorProto>,
    6 => g: Option<GraphProto>,
    22 => sparse_tensor: Option<SparseTensorProto>,
    7 => floats: Vec<f32>,
    8 => ints: Vec<i64>,
    9 => strings: Vec<Vec<u8>>,
}}
pub mod attribute_proto {
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(i32)]
    pub enum AttributeType {
        Undefined = 0,
        Float = 1,
        Int = 2,
        String = 3,
        Tensor = 4,
        Graph = 5,
        SparseTensor = 11,
        TypeProto = 13,
        Floats = 6,
        Ints = 7,
        Strings = 8,
        Tensors = 9,
        Graphs = 10,
        SparseTensors = 12,
        TypeProtos = 14,
    }
}
message! { ValueInfoProto {
    1 => name: String,
    2 => r#type: Option<TypeProto>,
}}
message! { NodeProto {
    1 => input: Vec<String>,
    2 => output: Vec<String>,
    4 => op_type: String,
    8 => overload: String,
    7 => domain: String,
    5 => attribute: Vec<AttributeProto>,
}}
message! { ModelProto {
    1 => ir_version: Option<i64>,
    8 => opset_import: Vec<OperatorSetIdProto>,
    7 => graph: Option<GraphProto>,
    25 => functions: Vec<FunctionProto>,
}}
message! { GraphProto {
    1 => node: Vec<NodeProto>,
    5 => initializer: Vec<TensorProto>,
    15 => sparse_initializer: Vec<SparseTensorProto>,
    11 => input: Vec<ValueInfoProto>,
    12 => output: Vec<ValueInfoProto>,
    13 => value_info: Vec<ValueInfoProto>,
}}
message! { TensorProto {
    1 => dims: Vec<i64>,
    2 => data_type: i32,
    3 => segment: Option<tensor_proto::Segment>,
    4 => float_data: Vec<f32>,
    5 => int32_data: Vec<i32>,
    6 => string_data: Vec<Vec<u8>>,
    7 => int64_data: Vec<i64>,
    8 => name: String,
    9 => raw_data: Bytes,
    10 => double_data: Vec<f64>,
    11 => uint64_data: Vec<u64>,
}}
pub mod tensor_proto {
    use super::{Input, Message};
    message! { Segment {} }
    macro_rules! data_types {
        ($($name:ident = $value:literal,)*) => {
            #[derive(Clone, Copy, Debug, PartialEq, Eq)]
            #[repr(i32)]
            pub enum DataType { $($name = $value,)* }

            impl TryFrom<i32> for DataType {
                type Error = String;
                fn try_from(n: i32) -> Result<Self, String> {
                    match n {
                        $($value => Ok(Self::$name),)*
                        _ => Err(format!("unknown enumeration value {n}")),
                    }
                }
            }
        };
    }
    data_types! {
        Undefined = 0,
        Float = 1,
        Uint8 = 2,
        Int8 = 3,
        Uint16 = 4,
        Int16 = 5,
        Int32 = 6,
        Int64 = 7,
        String = 8,
        Bool = 9,
        Float16 = 10,
        Double = 11,
        Uint32 = 12,
        Uint64 = 13,
        Complex64 = 14,
        Complex128 = 15,
        Bfloat16 = 16,
        Float8e4m3fn = 17,
        Float8e4m3fnuz = 18,
        Float8e5m2 = 19,
        Float8e5m2fnuz = 20,
        Uint4 = 21,
        Int4 = 22,
        Float4e2m1 = 23,
    }
}
message! { SparseTensorProto {
    1 => values: Option<TensorProto>,
    2 => indices: Option<TensorProto>,
    3 => dims: Vec<i64>,
}}
message! { TensorShapeProto {
    1 => dim: Vec<tensor_shape_proto::Dimension>,
}}
pub mod tensor_shape_proto {
    use super::{Field, Input, Message};
    use dimension::Value;

    #[derive(Clone, Debug, Default)]
    pub struct Dimension {
        pub value: Option<Value>,
    }
    pub mod dimension {
        #[derive(Clone, Debug)]
        pub enum Value {
            DimValue(i64),
            DimParam(String),
        }
    }
    impl Message for Dimension {
        fn merge(&mut self, input: &mut Input<'_>) -> Result<(), String> {
            while let Some((tag, wire)) = input.key()? {
                match tag {
                    1 => {
                        let mut n = 0;
                        n.read(input, wire)
                            .map_err(|e| format!("Dimension.value: {e}"))?;
                        self.value = Some(Value::DimValue(n));
                    }
                    2 => {
                        let mut s = String::new();
                        s.read(input, wire)
                            .map_err(|e| format!("Dimension.value: {e}"))?;
                        self.value = Some(Value::DimParam(s));
                    }
                    _ => input.skip(tag, wire)?,
                }
            }
            Ok(())
        }
    }
}
message! { TypeProto {
    1 => value: Option<TensorTypeProto>,
}}
message! { TensorTypeProto {
    1 => elem_type: i32,
    2 => shape: Option<TensorShapeProto>,
}}
message! { OperatorSetIdProto {
    1 => domain: String,
    2 => version: i64,
}}
message! { FunctionProto {
    1 => name: Option<String>,
    4 => input: Vec<String>,
    5 => output: Vec<String>,
    6 => attribute: Vec<String>,
    7 => node: Vec<NodeProto>,
    9 => opset_import: Vec<OperatorSetIdProto>,
    10 => domain: Option<String>,
    11 => attribute_proto: Vec<AttributeProto>,
    12 => value_info: Vec<ValueInfoProto>,
    13 => overload: String,
}}
