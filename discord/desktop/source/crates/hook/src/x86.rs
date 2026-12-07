//! x86-64 disassembly for the debug tools.

use std::ops::Range;

pub use iced_x86::Register;
use iced_x86::{Decoder, DecoderOptions, Instruction, Mnemonic, OpKind};

use crate::image::Image;

/// One decoded instruction.
pub struct Line {
   pub addr: usize,
   pub len: usize,
   pub text: String,
   /// The address a RIP-relative operand or a near branch points at.
   pub target: Option<usize>,
}

/// A decoded address. Only built for 64-bit hosts, where it always fits.
#[expect(clippy::cast_possible_truncation, reason = "x86_64 hosts only")]
const fn addr(value: u64) -> usize {
   value as usize
}

/// Whether `code` at `ip` is whole instructions that run the same from
/// anywhere: no RIP-relative operand and no branch.
#[must_use]
pub fn relocatable(code: &[u8], ip: usize) -> bool {
   let mut decoder = Decoder::with_ip(64, code, ip as u64, DecoderOptions::NONE);
   let mut instruction = Instruction::default();
   while decoder.can_decode() {
      decoder.decode_out(&mut instruction);
      if instruction.is_invalid()
         || instruction.is_ip_rel_memory_operand()
         || instruction.flow_control() != iced_x86::FlowControl::Next
      {
         return false;
      }
   }
   true
}

/// Up to `count` instructions decoded from `code`, which starts at `ip`. Stops
/// early at bytes that do not decode.
#[must_use]
pub fn disasm(code: &[u8], ip: usize, count: usize) -> Vec<Line> {
   let mut decoder = Decoder::with_ip(64, code, ip as u64, DecoderOptions::NONE);
   let mut instruction = Instruction::default();
   let mut lines = Vec::new();
   let mut offset = 0;
   while lines.len() < count && decoder.can_decode() {
      decoder.decode_out(&mut instruction);
      if instruction.is_invalid() {
         break;
      }
      let text = format_instruction(&instruction);
      let target = if instruction.is_ip_rel_memory_operand() {
         Some(instruction.ip_rel_memory_address())
      } else if instruction.near_branch_target() != 0 {
         Some(instruction.near_branch_target())
      } else {
         None
      };
      lines.push(Line {
         addr: ip + offset,
         len: instruction.len(),
         text,
         target: target.and_then(|target| usize::try_from(target).ok()),
      });
      offset += instruction.len();
   }
   lines
}

/// A small deterministic replacement for the iced Intel formatter. It emits
/// the mnemonic and the operands the locators parse, without linking the
/// formatter tables into the loader.
fn format_instruction(instruction: &Instruction) -> String {
   let mut out = String::new();
   if instruction.has_lock_prefix() {
      out.push_str("lock ");
   }
   if instruction.has_rep_prefix() {
      out.push_str("rep ");
   } else if instruction.has_repne_prefix() {
      out.push_str("repne ");
   }
   let mnemonic = instruction.mnemonic();
   if let Some(name) = mnemonic_name(mnemonic) {
      out.push_str(name);
   } else {
      out.push('m');
      out.push_str(&(mnemonic as u16).to_string());
   }
   for index in 0..instruction.op_count() {
      out.push(if index == 0 { ' ' } else { ',' });
      out.push_str(&format_operand(instruction, index, mnemonic));
   }
   out
}

fn format_operand(instruction: &Instruction, index: u32, mnemonic: Mnemonic) -> String {
   match instruction.op_kind(index) {
      OpKind::Register => register_text(instruction.op_register(index)),
      OpKind::Memory => {
         let mut out = String::new();
         if mnemonic != Mnemonic::Lea
            && let Some(prefix) = memory_prefix(instruction.memory_size().size())
         {
            out.push_str(prefix);
            out.push(' ');
         }
         out.push_str(&format_memory(instruction));
         out
      },
      OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64 => {
         format!("0x{:X}", instruction.near_branch_target())
      },
      OpKind::Immediate8 => hex(u64::from(instruction.immediate8())),
      OpKind::Immediate8to16 => hex(u64::from(instruction.immediate8to16().cast_unsigned())),
      OpKind::Immediate8to32 => hex(u64::from(instruction.immediate8to32().cast_unsigned())),
      OpKind::Immediate8to64 => hex(instruction.immediate8to64().cast_unsigned()),
      OpKind::Immediate16 => hex(u64::from(instruction.immediate16())),
      OpKind::Immediate32 => hex(u64::from(instruction.immediate32())),
      OpKind::Immediate32to64 => hex(instruction.immediate32to64().cast_unsigned()),
      OpKind::Immediate64 => hex(instruction.immediate64()),
      _ => "?".to_owned(),
   }
}

fn format_memory(instruction: &Instruction) -> String {
   let mut out = String::from("[");
   let mut first = true;
   let base = instruction.memory_base();
   if base != Register::None {
      out.push_str(&register_text(base));
      first = false;
   }
   let index = instruction.memory_index();
   if index != Register::None {
      if !first {
         out.push('+');
      }
      out.push_str(&register_text(index));
      let scale = instruction.memory_index_scale();
      if scale > 1 {
         out.push('*');
         out.push_str(&scale.to_string());
      }
      first = false;
   }
   let displacement = instruction.memory_displacement64();
   if displacement != 0 || first {
      if !first && displacement.cast_signed() >= 0 {
         out.push('+');
      }
      out.push_str(&signed_hex(displacement));
   }
   out.push(']');
   out
}

/// The textual name of a general-purpose register, or `None` for a register
/// the locators never match.
#[must_use]
pub const fn register_name(register: Register) -> Option<&'static str> {
   let name = match register {
      Register::RAX => "rax",
      Register::RCX => "rcx",
      Register::RDX => "rdx",
      Register::RBX => "rbx",
      Register::RSP => "rsp",
      Register::RBP => "rbp",
      Register::RSI => "rsi",
      Register::RDI => "rdi",
      Register::R8 => "r8",
      Register::R9 => "r9",
      Register::R10 => "r10",
      Register::R11 => "r11",
      Register::R12 => "r12",
      Register::R13 => "r13",
      Register::R14 => "r14",
      Register::R15 => "r15",
      Register::EAX => "eax",
      Register::ECX => "ecx",
      Register::EDX => "edx",
      Register::EBX => "ebx",
      Register::ESP => "esp",
      Register::EBP => "ebp",
      Register::ESI => "esi",
      Register::EDI => "edi",
      Register::R8D => "r8d",
      Register::R9D => "r9d",
      Register::R10D => "r10d",
      Register::R11D => "r11d",
      Register::R12D => "r12d",
      Register::R13D => "r13d",
      Register::R14D => "r14d",
      Register::R15D => "r15d",
      Register::AX => "ax",
      Register::CX => "cx",
      Register::DX => "dx",
      Register::BX => "bx",
      Register::SP => "sp",
      Register::BP => "bp",
      Register::SI => "si",
      Register::DI => "di",
      Register::R8W => "r8w",
      Register::R9W => "r9w",
      Register::R10W => "r10w",
      Register::R11W => "r11w",
      Register::R12W => "r12w",
      Register::R13W => "r13w",
      Register::R14W => "r14w",
      Register::R15W => "r15w",
      Register::AL => "al",
      Register::CL => "cl",
      Register::DL => "dl",
      Register::BL => "bl",
      Register::SPL => "spl",
      Register::BPL => "bpl",
      Register::SIL => "sil",
      Register::DIL => "dil",
      Register::R8L => "r8b",
      Register::R9L => "r9b",
      Register::R10L => "r10b",
      Register::R11L => "r11b",
      Register::R12L => "r12b",
      Register::R13L => "r13b",
      Register::R14L => "r14b",
      Register::R15L => "r15b",
      Register::RIP => "rip",
      Register::None => "none",
      _ => return None,
   };
   Some(name)
}

fn register_text(register: Register) -> String {
   register_name(register).map_or_else(|| format!("r{}", register as u16), str::to_owned)
}

const fn mnemonic_name(mnemonic: Mnemonic) -> Option<&'static str> {
   Some(match mnemonic {
      Mnemonic::Add => "add",
      Mnemonic::Adc => "adc",
      Mnemonic::And => "and",
      Mnemonic::Bsf => "bsf",
      Mnemonic::Bsr => "bsr",
      Mnemonic::Bt => "bt",
      Mnemonic::Btr => "btr",
      Mnemonic::Bts => "bts",
      Mnemonic::Call => "call",
      Mnemonic::Cdq => "cdq",
      Mnemonic::Cdqe => "cdqe",
      Mnemonic::Cmp => "cmp",
      Mnemonic::Cmpxchg => "cmpxchg",
      Mnemonic::Cqo => "cqo",
      Mnemonic::Dec => "dec",
      Mnemonic::Div => "div",
      Mnemonic::Idiv => "idiv",
      Mnemonic::Imul => "imul",
      Mnemonic::Inc => "inc",
      Mnemonic::Ja => "ja",
      Mnemonic::Jae => "jae",
      Mnemonic::Jb => "jb",
      Mnemonic::Jbe => "jbe",
      Mnemonic::Je => "je",
      Mnemonic::Jg => "jg",
      Mnemonic::Jge => "jge",
      Mnemonic::Jl => "jl",
      Mnemonic::Jle => "jle",
      Mnemonic::Jmp => "jmp",
      Mnemonic::Jne => "jne",
      Mnemonic::Jno => "jno",
      Mnemonic::Jnp => "jnp",
      Mnemonic::Jns => "jns",
      Mnemonic::Jo => "jo",
      Mnemonic::Jp => "jp",
      Mnemonic::Js => "js",
      Mnemonic::Lea => "lea",
      Mnemonic::Leave => "leave",
      Mnemonic::Mov => "mov",
      Mnemonic::Movsx => "movsx",
      Mnemonic::Movsxd => "movsxd",
      Mnemonic::Movzx => "movzx",
      Mnemonic::Mul => "mul",
      Mnemonic::Neg => "neg",
      Mnemonic::Nop => "nop",
      Mnemonic::Not => "not",
      Mnemonic::Or => "or",
      Mnemonic::Pop => "pop",
      Mnemonic::Popcnt => "popcnt",
      Mnemonic::Push => "push",
      Mnemonic::Ret => "ret",
      Mnemonic::Rol => "rol",
      Mnemonic::Ror => "ror",
      Mnemonic::Sar => "sar",
      Mnemonic::Sbb => "sbb",
      Mnemonic::Shl => "shl",
      Mnemonic::Shld => "shld",
      Mnemonic::Shr => "shr",
      Mnemonic::Shrd => "shrd",
      Mnemonic::Sub => "sub",
      Mnemonic::Test => "test",
      Mnemonic::Tzcnt => "tzcnt",
      Mnemonic::Lzcnt => "lzcnt",
      Mnemonic::Ud2 => "ud2",
      Mnemonic::Xchg => "xchg",
      Mnemonic::Xor => "xor",
      Mnemonic::Int3 => "int3",
      Mnemonic::Endbr64 => "endbr64",
      Mnemonic::Vzeroupper => "vzeroupper",
      _ => return None,
   })
}

const fn memory_prefix(size: usize) -> Option<&'static str> {
   match size {
      1 => Some("byte ptr"),
      2 => Some("word ptr"),
      4 => Some("dword ptr"),
      6 => Some("fword ptr"),
      8 => Some("qword ptr"),
      10 => Some("tbyte ptr"),
      16 => Some("xmmword ptr"),
      32 => Some("ymmword ptr"),
      64 => Some("zmmword ptr"),
      _ => None,
   }
}

fn hex(value: u64) -> String {
   if value <= 9 {
      value.to_string()
   } else {
      format!("{value:X}h")
   }
}

fn signed_hex(value: u64) -> String {
   let signed = value.cast_signed();
   if signed < 0 {
      format!("-{}", hex(signed.unsigned_abs()))
   } else {
      hex(value)
   }
}

/// The calling convention code in an image follows: Win64 in PE images,
/// System V in ELF ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Abi {
   Win64,
   SysV,
}

/// Where an integer argument sits at the `call`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Slot {
   Reg(Register),
   /// `[rsp + offset]`.
   Stack(u64),
}

impl Abi {
   #[must_use]
   pub const fn of(image: &Image<'_>) -> Self {
      if image.pdata.is_some() {
         Self::Win64
      } else {
         Self::SysV
      }
   }

   /// The integer argument registers, in order. The hidden return pointer is
   /// the first.
   #[must_use]
   pub const fn arg_regs(self) -> &'static [Register] {
      match self {
         Self::Win64 => &[Register::RCX, Register::RDX, Register::R8, Register::R9],
         Self::SysV => &[
            Register::RDI,
            Register::RSI,
            Register::RDX,
            Register::RCX,
            Register::R8,
            Register::R9,
         ],
      }
   }

   /// The `index`th integer argument register.
   ///
   /// # Panics
   ///
   /// When `index` is 4 or more, past what Win64 passes in registers.
   #[must_use]
   pub const fn arg(self, index: usize) -> Register {
      assert!(
         index < 4,
         "Win64 passes four integer arguments in registers"
      );
      self.arg_regs()[index]
   }

   /// Where the `index`th integer argument sits at the `call`. Win64 keeps a
   /// 32-byte shadow space below the stacked ones.
   #[must_use]
   pub const fn arg_slot(self, index: usize) -> Slot {
      let regs = self.arg_regs();
      if index < regs.len() {
         return Slot::Reg(regs[index]);
      }
      let shadow = match self {
         Self::Win64 => 0x20,
         Self::SysV => 0,
      };
      Slot::Stack(shadow + 8 * (index - regs.len()) as u64)
   }

   /// The registers a call may clobber.
   #[must_use]
   pub const fn volatile(self) -> &'static [Register] {
      match self {
         Self::Win64 => &[
            Register::RAX,
            Register::RCX,
            Register::RDX,
            Register::R8,
            Register::R9,
            Register::R10,
            Register::R11,
         ],
         Self::SysV => &[
            Register::RAX,
            Register::RCX,
            Register::RDX,
            Register::RSI,
            Register::RDI,
            Register::R8,
            Register::R9,
            Register::R10,
            Register::R11,
         ],
      }
   }
}

/// Tracks the constant an instruction loads: `mov reg, imm`, or `push imm;
/// pop reg`, the form size-optimized builds pick for small constants.
#[derive(Default)]
struct Constants {
   pushed: Option<u64>,
}

impl Constants {
   /// The constant `instruction` writes to its first operand.
   fn loaded(&mut self, instruction: &Instruction) -> Option<u64> {
      use iced_x86::{Mnemonic, OpKind};
      let immediate = |operand: u32| {
         matches!(
            instruction.op_kind(operand),
            OpKind::Immediate8
               | OpKind::Immediate8to32
               | OpKind::Immediate8to64
               | OpKind::Immediate32
               | OpKind::Immediate32to64
               | OpKind::Immediate64
         )
         .then(|| instruction.immediate(operand))
      };
      match instruction.mnemonic() {
         Mnemonic::Push => {
            self.pushed = immediate(0);
            None
         },
         Mnemonic::Pop => self.pushed.take(),
         Mnemonic::Mov => {
            self.pushed = None;
            immediate(1)
         },
         _ => {
            self.pushed = None;
            None
         },
      }
   }
}

/// What a function does with the struct its `index`th argument points at.
///
/// Like [`sret_stores`], control flow is followed linearly, so a use after the
/// pointer's register is reused is missed and never misread. Unlike it,
/// decoding runs past each `ret` to the end of `code`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ArgUse {
   /// The end of the furthest read or write through the pointer.
   pub extent: usize,
   /// Each call, with the struct offset each of the first four argument
   /// registers stands for: `lea reg, [ptr+offset]`, or a slot `reg` points
   /// at that a 16-byte move filled from `[ptr+offset]`.
   pub calls: Vec<[Option<usize>; 4]>,
   /// `rep movsb` copies out of the struct.
   pub copies: Vec<StructCopy>,
   /// Offsets whose value indexes a jump table.
   pub dispatches: Vec<usize>,
   /// Each write through the pointer, in decoding order.
   pub stores: Vec<Store>,
}

/// A write into the struct [`arg_use`] follows.
#[derive(Debug, PartialEq, Eq)]
pub struct Store {
   pub offset: usize,
   /// A `rep movsb` counts as one store of the copied length.
   pub size: usize,
   /// The value written, when an immediate or a register loaded with one
   /// gives it, as in `mov [ptr], imm`, `or [ptr], -1` and `and [ptr], 0`.
   pub constant: Option<u64>,
}

/// A `rep movsb` out of the struct [`arg_use`] follows.
#[derive(Debug, PartialEq, Eq)]
pub struct StructCopy {
   pub offset: usize,
   pub len: usize,
   /// How many calls come before it.
   pub after_calls: usize,
}

/// What a register holds, as the struct offset it relates to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Holds {
   /// A pointer to the field at this offset.
   Pointer(usize),
   /// The value of the field at this offset.
   Value(usize),
   /// A pointer to a slot copied from the field at this offset.
   Slot(usize),
}

/// The registers [`arg_use`] follows, and what it found so far.
struct ArgTracker {
   held: Vec<(Register, Holds)>,
   constant: Vec<(Register, u64)>,
   /// Frame slots `[rsp|rbp+displacement]` a held register was saved to.
   spilled: Vec<((Register, u64), Holds)>,
   found: ArgUse,
}

impl ArgTracker {
   /// Larger displacements are globals or stack slots, not struct fields.
   const FIELD_LIMIT: u64 = 0x1000;

   fn holds(&self, register: Register) -> Option<Holds> {
      let register = register.full_register();
      self
         .held
         .iter()
         .find(|(held, _)| *held == register)
         .map(|&(_, holds)| holds)
   }

   fn pointer(&self, register: Register) -> Option<usize> {
      match self.holds(register)? {
         Holds::Pointer(offset) => Some(offset),
         _ => None,
      }
   }

   fn value(&self, register: Register) -> Option<usize> {
      match self.holds(register)? {
         Holds::Value(offset) => Some(offset),
         _ => None,
      }
   }

   /// The struct offset `[base+displacement]` reaches, when `base` points
   /// into it.
   fn field(&self, base: Register, displacement: u64) -> Option<usize> {
      (displacement < Self::FIELD_LIMIT)
         .then(|| Some(self.pointer(base)? + addr(displacement)))
         .flatten()
   }

   /// The struct offset of `instruction`'s memory operand, and which operand
   /// it is.
   fn memory_field(&self, instruction: &Instruction) -> Option<(u32, usize)> {
      use iced_x86::OpKind;
      let operand =
         (0..instruction.op_count()).find(|&op| instruction.op_kind(op) == OpKind::Memory)?;
      (instruction.memory_index() == Register::None)
         .then(|| {
            self.field(
               instruction.memory_base(),
               instruction.memory_displacement64(),
            )
         })
         .flatten()
         .map(|offset| (operand, offset))
   }

   fn constant(&self, register: Register) -> Option<u64> {
      let register = register.full_register();
      self
         .constant
         .iter()
         .find(|(held, _)| *held == register)
         .map(|&(_, value)| value)
   }

   /// The value `instruction` leaves in its `size`-byte memory operand, when
   /// it is known.
   fn stored(&self, instruction: &Instruction, size: usize) -> Option<u64> {
      use iced_x86::{Mnemonic, OpKind};
      let mask = if size >= 8 {
         u64::MAX
      } else {
         (1 << (8 * size)) - 1
      };
      let source = match instruction.op1_kind() {
         OpKind::Register => self.constant(instruction.op1_register())?,
         OpKind::Immediate8
         | OpKind::Immediate16
         | OpKind::Immediate32
         | OpKind::Immediate8to16
         | OpKind::Immediate8to32
         | OpKind::Immediate8to64
         | OpKind::Immediate32to64
         | OpKind::Immediate64 => instruction.immediate(1),
         _ => return None,
      } & mask;
      match instruction.mnemonic() {
         Mnemonic::Mov => Some(source),
         Mnemonic::Or if source == mask => Some(mask),
         Mnemonic::And if source == 0 => Some(0),
         _ => None,
      }
   }

   /// The writes `instruction` makes into the struct.
   fn store(&mut self, instruction: &Instruction, memory: &iced_x86::UsedMemory) {
      use iced_x86::{Mnemonic, OpAccess};
      if !matches!(
         memory.access(),
         OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
      ) || memory.index() != Register::None
      {
         return;
      }
      let Some(offset) = self.field(memory.base(), memory.displacement()) else {
         return;
      };
      let store = if instruction.mnemonic() == Mnemonic::Movsb {
         let Some(len) = self
            .constant(Register::RCX)
            .filter(|_| instruction.has_rep_prefix())
         else {
            return;
         };
         Store {
            offset,
            size: addr(len),
            constant: None,
         }
      } else {
         let size = memory.memory_size().size();
         Store {
            offset,
            size,
            constant: self.stored(instruction, size),
         }
      };
      self.found.stores.push(store);
   }

   fn call(&mut self, abi: Abi) {
      let stands_for = |register| match self.holds(register)? {
         Holds::Pointer(offset) | Holds::Slot(offset) => Some(offset),
         Holds::Value(_) => None,
      };
      let args = [0, 1, 2, 3].map(|arg| stands_for(abi.arg(arg)));
      self.found.calls.push(args);
      self
         .held
         .retain(|(register, _)| !abi.volatile().contains(register));
      self
         .constant
         .retain(|(register, _)| !abi.volatile().contains(register));
   }

   /// Follows a held register through a frame slot: Windows builds keep the
   /// pointer on the stack across calls and reload it before each use.
   fn spill(&mut self, instruction: &Instruction) -> Option<(Register, Holds)> {
      use iced_x86::{Code, OpKind};
      let base = instruction.memory_base();
      if instruction.memory_index() != Register::None
         || !matches!(base, Register::RSP | Register::RBP)
      {
         return None;
      }
      let slot = (base, instruction.memory_displacement64());
      if instruction.op0_kind() == OpKind::Memory {
         self.spilled.retain(|(held, _)| *held != slot);
         if instruction.code() == Code::Mov_rm64_r64
            && let Some(holds) = self.holds(instruction.op1_register())
         {
            self.spilled.push((slot, holds));
         }
         return None;
      }
      (instruction.code() == Code::Mov_r64_rm64)
         .then(|| self.spilled.iter().find(|(held, _)| *held == slot))
         .flatten()
         .map(|&(_, holds)| (instruction.op0_register().full_register(), holds))
   }

   /// What `instruction` makes its first operand hold, and the copies and
   /// dispatches it shows.
   fn step(&mut self, instruction: &Instruction) -> Option<(Register, Holds)> {
      use iced_x86::{Code, Mnemonic, OpKind};
      let target = (instruction.op0_kind() == OpKind::Register)
         .then(|| instruction.op0_register().full_register());
      let sixteen = matches!(
         instruction.mnemonic(),
         Mnemonic::Movups | Mnemonic::Movaps | Mnemonic::Movdqu | Mnemonic::Movdqa
      );
      match (
         instruction.mnemonic(),
         self.memory_field(instruction),
         target,
      ) {
         (Mnemonic::Lea, Some((1, offset)), Some(target)) => Some((target, Holds::Pointer(offset))),
         (Mnemonic::Lea, None, Some(target))
            if !instruction.is_ip_rel_memory_operand()
               && instruction.memory_index() == Register::None =>
         {
            Some((target, Holds::Value(self.value(instruction.memory_base())?)))
         },
         (Mnemonic::Mov, Some((1, offset)), Some(target))
            if instruction.code() == Code::Mov_r64_rm64 =>
         {
            Some((target, Holds::Value(offset)))
         },
         (Mnemonic::Mov, None, Some(target))
            if matches!(instruction.code(), Code::Mov_r64_rm64 | Code::Mov_rm64_r64)
               && instruction.op1_kind() == OpKind::Register =>
         {
            Some((target, self.holds(instruction.op1_register())?))
         },
         (Mnemonic::Add | Mnemonic::Sub, None, Some(target))
            if matches!(
               instruction.op1_kind(),
               OpKind::Immediate8
                  | OpKind::Immediate8to32
                  | OpKind::Immediate8to64
                  | OpKind::Immediate32
                  | OpKind::Immediate32to64
            ) =>
         {
            Some((target, Holds::Value(self.value(target)?)))
         },
         (mnemonic, None, Some(target))
            if is_cmov(mnemonic) && instruction.op1_kind() == OpKind::Register =>
         {
            let source = instruction.op1_register();
            if let Some(offset) = self.value(source)
               && !matches!(
                  self.holds(target),
                  Some(Holds::Pointer(_) | Holds::Slot(_))
               )
            {
               Some((target, Holds::Value(offset)))
            } else if let Some(offset) = self.value(target)
               && self.holds(source).is_none()
            {
               Some((target, Holds::Value(offset)))
            } else {
               None
            }
         },
         (_, Some((1, offset)), Some(target)) if sixteen => Some((target, Holds::Value(offset))),
         (..)
            if sixteen
               && instruction.op0_kind() == OpKind::Memory
               && instruction.memory_displacement64() == 0
               && instruction.memory_index() == Register::None =>
         {
            let offset = self.value(instruction.op1_register())?;
            Some((
               instruction.memory_base().full_register(),
               Holds::Slot(offset),
            ))
         },
         (Mnemonic::Movsxd, ..) => {
            let offset = self.value(instruction.memory_index())?;
            self.found.dispatches.push(offset);
            None
         },
         (Mnemonic::Movsb, ..) if instruction.has_rep_prefix() => {
            let offset = self.pointer(Register::RSI)?;
            let &(_, len) = self
               .constant
               .iter()
               .find(|(register, _)| *register == Register::RCX)?;
            self.found.copies.push(StructCopy {
               offset,
               len: addr(len),
               after_calls: self.found.calls.len(),
            });
            None
         },
         _ => None,
      }
   }
}

/// Whether `mnemonic` is a conditional move (`cmovcc`).
const fn is_cmov(mnemonic: Mnemonic) -> bool {
   matches!(
      mnemonic,
      Mnemonic::Cmova
         | Mnemonic::Cmovae
         | Mnemonic::Cmovb
         | Mnemonic::Cmovbe
         | Mnemonic::Cmove
         | Mnemonic::Cmovg
         | Mnemonic::Cmovge
         | Mnemonic::Cmovl
         | Mnemonic::Cmovle
         | Mnemonic::Cmovne
         | Mnemonic::Cmovno
         | Mnemonic::Cmovnp
         | Mnemonic::Cmovns
         | Mnemonic::Cmovo
         | Mnemonic::Cmovp
         | Mnemonic::Cmovs
   )
}

/// Reads [`ArgUse`] for the struct the `index`th argument points at in `code`
/// at `ip`.
#[must_use]
pub fn arg_use(abi: Abi, index: usize, code: &[u8], ip: usize) -> ArgUse {
   use iced_x86::{InstructionInfoFactory, Mnemonic, OpAccess, OpKind};

   let mut decoder = Decoder::with_ip(64, code, ip as u64, DecoderOptions::NONE);
   let mut factory = InstructionInfoFactory::new();
   let mut constants = Constants::default();
   let mut pending_constants: Vec<(usize, Vec<(Register, u64)>)> = Vec::new();
   let mut tracker = ArgTracker {
      held: vec![(abi.arg(index), Holds::Pointer(0))],
      constant: Vec::new(),
      spilled: Vec::new(),
      found: ArgUse::default(),
   };
   while decoder.can_decode() {
      let instruction = decoder.decode();
      if instruction.is_invalid() {
         break;
      }
      let current_ip = addr(instruction.ip());
      for at in (0..pending_constants.len()).rev() {
         if pending_constants[at].0 <= current_ip {
            let (target, saved) = pending_constants.swap_remove(at);
            if target == current_ip {
               for (register, value) in saved {
                  if tracker.constant(register).is_none() {
                     tracker.constant.push((register, value));
                  }
               }
            }
         }
      }
      if instruction.mnemonic() == Mnemonic::Jmp {
         let target = addr(instruction.near_branch_target());
         if target > current_ip && target < ip + code.len() && !tracker.constant.is_empty() {
            pending_constants.push((target, tracker.constant.clone()));
         }
         tracker.constant.clear();
         continue;
      }
      if instruction.mnemonic() == Mnemonic::Call {
         tracker.call(abi);
         continue;
      }
      let info = factory.info(&instruction);
      for memory in info.used_memory() {
         if memory.index() == Register::None
            && let Some(offset) = tracker.field(memory.base(), memory.displacement())
         {
            tracker.found.extent = tracker
               .found
               .extent
               .max(offset + memory.memory_size().size());
         }
         tracker.store(&instruction, memory);
      }
      let new = tracker
         .spill(&instruction)
         .or_else(|| tracker.step(&instruction));
      let loaded = constants.loaded(&instruction);
      let written = info
         .used_registers()
         .iter()
         .filter(|used| {
            matches!(
               used.access(),
               OpAccess::Write
                  | OpAccess::CondWrite
                  | OpAccess::ReadWrite
                  | OpAccess::ReadCondWrite
            )
         })
         .map(|used| used.register().full_register())
         .collect::<Vec<_>>();
      tracker
         .held
         .retain(|(register, _)| !written.contains(register));
      tracker
         .constant
         .retain(|(register, _)| !written.contains(register));
      // A moved frame base, a push among them, leaves its slots elsewhere.
      tracker
         .spilled
         .retain(|((base, _), _)| !written.contains(base));
      if let Some(new) = new {
         tracker.held.retain(|(register, _)| *register != new.0);
         tracker.held.push(new);
      }
      if let Some(value) = loaded
         && instruction.op0_kind() == OpKind::Register
      {
         tracker
            .constant
            .push((instruction.op0_register().full_register(), value));
      }
   }
   tracker.found
}

/// The `(offset, size)` stores a function makes through its hidden return
/// pointer, the first argument register on entry.
///
/// Decoding stops at the first `ret`, and a `memcpy` into the pointer counts
/// as one store of the copied length. It shows how large the returned
/// struct is and which fields the constructor sets, so a layout baked into a
/// caller can be checked against a new build. Control flow is followed
/// linearly, which suits the straight-line constructors it is for.
#[must_use]
pub fn sret_stores(abi: Abi, code: &[u8], ip: usize) -> Vec<(usize, usize)> {
   use iced_x86::{Code, InstructionInfoFactory, Mnemonic, OpAccess, OpKind};

   let writes = |access: OpAccess| {
      matches!(
         access,
         OpAccess::Write | OpAccess::CondWrite | OpAccess::ReadWrite | OpAccess::ReadCondWrite
      )
   };
   let (dest, len) = (abi.arg(0), abi.arg(2));

   let mut decoder = Decoder::with_ip(64, code, ip as u64, DecoderOptions::NONE);
   let mut factory = InstructionInfoFactory::new();
   let mut constants = Constants::default();
   let mut holders = vec![dest];
   let mut len_imm = None;
   let mut stores = Vec::new();
   while decoder.can_decode() {
      let instruction = decoder.decode();
      if instruction.is_invalid() || instruction.mnemonic() == Mnemonic::Ret {
         break;
      }
      if instruction.mnemonic() == Mnemonic::Call {
         if holders.contains(&dest)
            && let Some(len) = len_imm
         {
            stores.push((0, len));
         }
         holders.retain(|register| !abi.volatile().contains(register));
         len_imm = None;
         continue;
      }
      let constant = constants.loaded(&instruction);
      let info = factory.info(&instruction);
      for memory in info.used_memory() {
         if writes(memory.access())
            && holders.contains(&memory.base())
            && memory.index() == Register::None
         {
            stores.push((addr(memory.displacement()), memory.memory_size().size()));
         }
      }
      let copied = matches!(instruction.code(), Code::Mov_r64_rm64 | Code::Mov_rm64_r64)
         && instruction.op0_kind() == OpKind::Register
         && instruction.op1_kind() == OpKind::Register
         && holders.contains(&instruction.op1_register());
      let written = info
         .used_registers()
         .iter()
         .filter(|used| writes(used.access()))
         .map(|used| used.register().full_register())
         .collect::<Vec<_>>();
      for register in written {
         holders.retain(|&held| held != register);
         if copied && register == instruction.op0_register() {
            holders.push(register);
         }
         if register == len {
            len_imm = constant.and_then(|value| usize::try_from(value).ok());
         }
      }
   }
   stores
}

/// One `DebugStruct::field(name, &self.field)` call in a derived `Debug::fmt`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DebugField {
   /// Address and length of the field name literal.
   pub name: usize,
   pub name_len: usize,
   /// Offset of the field in `self`.
   pub offset: usize,
   /// The `&dyn Debug` vtable passed for the field, whose slot 3 is its `fmt`.
   pub vtable: Option<usize>,
}

/// The fields a derived `Debug::fmt` prints, in code order.
///
/// Each field is a call `field(builder, name, len, &self.field, vtable)` with
/// its arguments in `abi`'s slots: a `lea` of the name, a constant length,
/// `lea [self + off]` (or `self` after `add self, off`) and a `lea` of the
/// vtable. `self` is the register the first argument is first copied into.
/// Cold blocks are decoded linearly too, so fields printed out of line count.
#[must_use]
#[expect(clippy::too_many_lines, reason = "one match arm per instruction shape")]
pub fn debug_fields(abi: Abi, code: &[u8], ip: usize) -> Vec<DebugField> {
   use std::collections::HashMap;

   use iced_x86::{Code, Mnemonic, OpKind};

   #[derive(Clone, Copy)]
   enum Value {
      Rip(usize),
      Field(usize),
      Imm(u64),
   }

   let mut decoder = Decoder::with_ip(64, code, ip as u64, DecoderOptions::NONE);
   let mut constants = Constants::default();
   let mut this = None;
   let mut added = 0usize;
   let mut regs: HashMap<Register, Value> = HashMap::new();
   let mut stack: HashMap<u64, Value> = HashMap::new();
   let mut fields = Vec::new();
   while decoder.can_decode() {
      let ins = decoder.decode();
      if ins.is_invalid() {
         continue;
      }
      let constant = constants.loaded(&ins);
      let dst = (ins.op_count() > 0 && ins.op0_kind() == OpKind::Register)
         .then(|| ins.op0_register().full_register());
      let to_this = dst.is_some() && dst == this;
      let self_lea = ins.mnemonic() == Mnemonic::Lea
         && Some(ins.memory_base()) == this
         && ins.memory_index() == Register::None;
      // Any other write to `self`'s register means it no longer holds `self`.
      // The epilogue's `pop` is the exception: cold blocks decoded after the
      // `ret` are reached from the body and still have `self` there.
      if to_this
         && !matches!(
            ins.mnemonic(),
            Mnemonic::Add | Mnemonic::Inc | Mnemonic::Pop
         )
         && !self_lea
      {
         this = None;
         added = 0;
      }
      match (ins.mnemonic(), dst) {
         (Mnemonic::Mov, Some(_))
            if this.is_none()
               && matches!(ins.code(), Code::Mov_r64_rm64 | Code::Mov_rm64_r64)
               && ins.op1_kind() == OpKind::Register
               && ins.op1_register() == abi.arg(0) =>
         {
            this = dst;
         },
         (Mnemonic::Lea, Some(dst)) => {
            let value = if ins.is_ip_rel_memory_operand() {
               Some(Value::Rip(addr(ins.ip_rel_memory_address())))
            } else if self_lea {
               added
                  .checked_add(addr(ins.memory_displacement64()))
                  .map(Value::Field)
            } else {
               None
            };
            match value {
               Some(Value::Field(offset)) if to_this => added = offset,
               Some(value) => {
                  regs.insert(dst, value);
               },
               None => {
                  regs.remove(&dst);
               },
            }
         },
         (Mnemonic::Add, Some(_)) if to_this => {
            // A register, a negative or an overflowing step loses track of `self`.
            if let Some(sum) = ins
               .try_immediate(1)
               .ok()
               .and_then(|step| i64::try_from(step).ok())
               .and_then(|step| usize::try_from(step).ok())
               .and_then(|step| added.checked_add(step))
            {
               added = sum;
            } else {
               this = None;
               added = 0;
            }
         },
         (Mnemonic::Inc, Some(_)) if to_this => added = added.saturating_add(1),
         (Mnemonic::Mov | Mnemonic::Pop, Some(dst)) => {
            let value = match constant {
               Some(value) => Some(Value::Imm(value)),
               None if ins.op_count() < 2 || ins.op1_kind() != OpKind::Register => None,
               None if Some(ins.op1_register().full_register()) == this => {
                  Some(Value::Field(added))
               },
               None => regs.get(&ins.op1_register().full_register()).copied(),
            };
            match value {
               Some(value) => regs.insert(dst, value),
               None => regs.remove(&dst),
            };
         },
         (Mnemonic::Mov, None)
            if ins.op0_kind() == OpKind::Memory
               && ins.memory_base() == Register::RSP
               && ins.memory_index() == Register::None
               && ins.op1_kind() == OpKind::Register =>
         {
            match regs.get(&ins.op1_register().full_register()) {
               Some(&value) => stack.insert(ins.memory_displacement64(), value),
               None => stack.remove(&ins.memory_displacement64()),
            };
         },
         (Mnemonic::Call, _) => {
            let arg = |index: usize| match abi.arg_slot(index) {
               Slot::Reg(register) => regs.get(&register),
               Slot::Stack(offset) => stack.get(&offset),
            };
            if let (Some(Value::Rip(name)), Some(Value::Imm(len)), Some(Value::Field(offset))) =
               (arg(1), arg(2), arg(3))
               && (1..64).contains(len)
            {
               fields.push(DebugField {
                  name: *name,
                  name_len: addr(*len),
                  offset: *offset,
                  vtable: match arg(4) {
                     Some(Value::Rip(at)) => Some(*at),
                     _ => None,
                  },
               });
            }
            // `self` lives in a callee-saved register, so it survives the call.
            regs.clear();
            stack.clear();
         },
         (Mnemonic::Jmp | Mnemonic::Ret, _) => {
            regs.clear();
            stack.clear();
            added = 0;
         },
         _ => {},
      }
   }
   fields
}

/// The length and callee of the call starting `code`, which sits at `ip`:
/// `call rel32`, or `call [rip + slot]` through a pointer to code, the form
/// ELF builds without a PLT take for most calls.
#[must_use]
pub fn call_target(image: &Image<'_>, code: &[u8], ip: usize) -> Option<(usize, usize)> {
   let rel = |at: usize| {
      let bytes = code.get(at..at + 4)?;
      Some(i32::from_le_bytes(bytes.try_into().ok()?) as isize)
   };
   match code {
      [0xE8, ..] => Some((5, (ip + 5).checked_add_signed(rel(1)?)?)),
      [0xFF, 0x15, ..] => {
         let slot = (ip + 6).checked_add_signed(rel(2)?)?;
         let callee = image
            .read_usize(slot)
            .filter(|&callee| image.is_code(callee))?;
         Some((6, callee))
      },
      _ => None,
   }
}

/// The target of the `jmp rel32` or `jmp [rip + slot]` starting `code`,
/// which sits at `ip`.
#[must_use]
pub fn jump_target(image: &Image<'_>, code: &[u8], ip: usize) -> Option<usize> {
   let rel = |at: usize| {
      let bytes = code.get(at..at + 4)?;
      Some(i32::from_le_bytes(bytes.try_into().ok()?) as isize)
   };
   match code {
      [0xE9, ..] => (ip + 5).checked_add_signed(rel(1)?),
      [0xFF, 0x25, ..] => image.read_usize((ip + 6).checked_add_signed(rel(2)?)?),
      _ => None,
   }
}

/// An instruction that points at an address, and the function holding it.
pub struct CodeRef {
   pub function: usize,
   pub line: Line,
}

/// The instructions in `image` whose RIP-relative operand or near branch
/// points into `targets`, confirmed by decoding their function.
#[must_use]
pub fn code_refs(image: &Image<'_>, targets: Range<usize>) -> Vec<CodeRef> {
   image
      .rip_refs(targets)
      .into_iter()
      .filter_map(|(field, target)| {
         let (start, end) = image.function_bounds(field)?;
         let line = disasm(image.read(start, end - start)?, start, usize::MAX)
            .into_iter()
            .find(|line| (line.addr..line.addr + line.len).contains(&field))?;
         (line.target == Some(target)).then_some(CodeRef {
            function: start,
            line,
         })
      })
      .collect()
}

/// How far before a match a string literal can start. Rust merges literals
/// into one blob, so code loads the start of the literal, not the match.
const LITERAL_REACH: usize = 512;

/// The code that loads the string literal holding the bytes at `at`: the
/// loads of the closest literal start at or before it.
#[must_use]
pub fn literal_loads(image: &Image<'_>, at: usize) -> Vec<CodeRef> {
   let mut loads = code_refs(image, at.saturating_sub(LITERAL_REACH)..at + 1);
   let start = loads.iter().filter_map(|load| load.line.target).max();
   loads.retain(|load| load.line.target == start);
   loads
}

#[cfg(test)]
mod tests {
   use super::*;

   #[test]
   fn disasm_keeps_negative_displacements_signed() {
      let code = [0x48, 0x8B, 0x45, 0xF0, 0xF3, 0xC3];
      let lines = disasm(&code, 0x1000, 2);
      assert_eq!(lines[0].text, "mov rax,qword ptr [rbp-10h]");
      assert_eq!(lines[1].text, "rep ret");
   }

   #[test]
   fn register_names_cover_the_argument_registers() {
      assert_eq!(register_name(Register::RDI), Some("rdi"));
      assert_eq!(register_name(Register::R8D), Some("r8d"));
      assert_eq!(register_name(Register::XMM0), None);
   }

   #[test]
   fn sret_stores_follow_the_return_pointer() {
      let code = [
         0x48, 0x89, 0xC8, // mov rax, rcx
         0x88, 0x90, 0x23, 0x03, 0x00, 0x00, // mov [rax+0x323], dl
         0x48, 0x83, 0xA0, 0x80, 0x00, 0x00, 0x00, 0x00, // and qword ptr [rax+0x80], 0
         0x48, 0x89, 0x51, 0x08, // mov [rcx+8], rdx
         0x48, 0x89, 0xC1, // mov rcx, rax
         0x41, 0xB8, 0x40, 0x00, 0x00, 0x00, // mov r8d, 0x40
         0xE8, 0x00, 0x00, 0x00, 0x00, // call memcpy
         0x48, 0x89, 0x48, 0x10, // mov [rax+0x10], rcx: rax no longer holds it
         0xC3, // ret
         0x48, 0x89, 0x01, // mov [rcx], rax: past the ret
      ];
      assert_eq!(
         sret_stores(Abi::Win64, &code, 0x1000),
         [(0x323, 1), (0x80, 8), (8, 8), (0, 0x40)]
      );
   }

   #[test]
   fn arg_use_reads_send_in_the_linux_build_from_2026_11_23() {
      // Pieces of `ReqwestTransport::send` from the build whose request grew
      // past 0xF0 bytes.
      let code = [
         0x48, 0x89, 0xF3, // mov rbx, rsi
         0xE8, 0x00, 0x00, 0x00, 0x00, // call
         0x48, 0x8B, 0x83, 0x08, 0x01, 0x00, 0x00, // mov rax, [rbx+0x108]
         0x48, 0x8D, 0x94, 0x24, 0x80, 0x09, 0x00, 0x00, // lea rdx, [rsp+0x980]
         0x48, 0x89, 0x42, 0x10, // mov [rdx+0x10], rax
         0x0F, 0x10, 0x83, 0xF8, 0x00, 0x00, 0x00, // movups xmm0, [rbx+0xF8]
         0x0F, 0x29, 0x02, // movaps [rdx], xmm0
         0x48, 0x8D, 0x8B, 0xB0, 0x00, 0x00, 0x00, // lea rcx, [rbx+0xB0]
         0xE8, 0x00, 0x00, 0x00, 0x00, // call: the request from method and URL
         0x6A, 0x60, // push 0x60
         0x59, // pop rcx
         0x48, 0x89, 0xD7, // mov rdi, rdx
         0x48, 0x89, 0xDE, // mov rsi, rbx
         0xF3, 0xA4, // rep movsb: the headers
         0x48, 0x8B, 0x43, 0x78, // mov rax, [rbx+0x78]
         0x49, 0x63, 0x04, 0x87, // movsxd rax, [r15+rax*4]: the body's tag
         0xC3, // ret
         0x40, 0x8A, 0xAB, 0x62, 0x01, 0x00, 0x00, // mov bpl, [rbx+0x162]: past the ret
      ];
      let used = arg_use(Abi::SysV, 1, &code, 0x1000);
      assert_eq!(used.extent, 0x163);
      assert_eq!(
         used.calls,
         [
            [None, Some(0), None, None],
            [None, None, Some(0xF8), Some(0xB0)]
         ]
      );
      assert_eq!(
         used.copies,
         [StructCopy {
            offset: 0,
            len: 0x60,
            after_calls: 2,
         }]
      );
      assert_eq!(used.dispatches, [0x78]);
   }

   #[test]
   fn arg_use_reads_constant_stores_through_the_return_pointer() {
      // Pieces of `SendFuture::poll` from the Linux build 2233: its Pending
      // return, and the tail its Err and Ok returns share.
      let code = [
         0x49, 0x89, 0xFE, // mov r14, rdi
         0x49, 0x83, 0x0E, 0xFF, // or qword [r14], -1: Pending
         0xE9, 0xEB, 0x02, 0x00, 0x00, // jmp
         0x6A, 0x02, // push 2
         0x5D, // pop rbp
         0xE8, 0xF2, 0x7F, 0x07, 0xFA, // call: rbp survives it
         0x49, 0x89, 0x2E, // mov [r14], rbp: Err
         0x4D, 0x89, 0x6E, 0x08, // mov [r14+8], r13
         0x49, 0x8D, 0x7E, 0x28, // lea rdi, [r14+0x28]
         0xB9, 0x50, 0x01, 0x00, 0x00, // mov ecx, 0x150
         0xF3, 0xA4, // rep movsb
         0x49, 0xC7, 0x86, 0x78, 0x01, 0x00, 0x00, 0x01, 0x00, 0x00,
         0x00, // mov qword [r14+0x178], 1
         0x41, 0x0F, 0x11, 0x86, 0x90, 0x01, 0x00, 0x00, // movups [r14+0x190], xmm0
         0x66, 0x41, 0x89, 0x96, 0xC0, 0x01, 0x00, 0x00, // mov [r14+0x1C0], dx
      ];
      let store = |offset, size, constant| Store {
         offset,
         size,
         constant,
      };
      assert_eq!(
         arg_use(Abi::SysV, 0, &code, 0x1000).stores,
         [
            store(0, 8, Some(u64::MAX)),
            store(0, 8, Some(2)),
            store(8, 8, None),
            store(0x28, 0x150, None),
            store(0x178, 8, Some(1)),
            store(0x190, 0x10, None),
            store(0x1C0, 2, None),
         ]
      );
   }

   #[test]
   fn arg_use_follows_the_request_through_a_frame_slot() {
      // Pieces of `ReqwestTransport::send` from the Windows build, which keeps
      // the request on the stack and reloads it before each use.
      let code = [
         0x48, 0x89, 0x95, 0xB0, 0x0B, 0x00, 0x00, // mov [rbp+0xBB0], rdx
         0xE8, 0x00, 0x00, 0x00, 0x00, // call
         0x48, 0x8B, 0x95, 0xB0, 0x0B, 0x00, 0x00, // mov rdx, [rbp+0xBB0]
         0x48, 0x8D, 0x5A, 0x60, // lea rbx, [rdx+0x60]
         0x48, 0x8B, 0x03, // mov rax, [rbx]
         0x48, 0x63, 0x04, 0x81, // movsxd rax, [rcx+rax*4]: the body's tag
         0x48, 0x8B, 0x8D, 0xB0, 0x0B, 0x00, 0x00, // mov rcx, [rbp+0xBB0]
         0x48, 0x8B, 0x81, 0xD0, 0x00, 0x00, 0x00, // mov rax, [rcx+0xD0]
         0x4C, 0x8D, 0x85, 0xB0, 0x07, 0x00, 0x00, // lea r8, [rbp+0x7B0]
         0x49, 0x89, 0x40, 0x10, // mov [r8+0x10], rax
         0x0F, 0x10, 0x81, 0xC0, 0x00, 0x00, 0x00, // movups xmm0, [rcx+0xC0]
         0x41, 0x0F, 0x29, 0x00, // movaps [r8], xmm0
         0x48, 0x8B, 0x81, 0xA8, 0x00, 0x00, 0x00, // mov rax, [rcx+0xA8]
         0x4C, 0x8D, 0x8D, 0xD0, 0x09, 0x00, 0x00, // lea r9, [rbp+0x9D0]
         0x49, 0x89, 0x41, 0x10, // mov [r9+0x10], rax
         0x0F, 0x10, 0x81, 0x98, 0x00, 0x00, 0x00, // movups xmm0, [rcx+0x98]
         0x41, 0x0F, 0x29, 0x01, // movaps [r9], xmm0
         0x48, 0x8D, 0x4D, 0xA0, // lea rcx, [rbp-0x60]
         0xE8, 0x00, 0x00, 0x00, 0x00, // call: the request from method and URL
         0x6A, 0x60, // push 0x60
         0x59, // pop rcx
         0x4C, 0x8D, 0x85, 0xD0, 0x09, 0x00, 0x00, // lea r8, [rbp+0x9D0]
         0x4C, 0x89, 0xC7, // mov rdi, r8
         0x48, 0x8B, 0xB5, 0xB0, 0x0B, 0x00, 0x00, // mov rsi, [rbp+0xBB0]
         0xF3, 0xA4, // rep movsb: the headers
      ];
      let used = arg_use(Abi::Win64, 1, &code, 0x1000);
      assert_eq!(
         used.calls,
         [
            [None, Some(0), None, None],
            [None, Some(0), Some(0xC0), Some(0x98)]
         ]
      );
      assert_eq!(
         used.copies,
         [StructCopy {
            offset: 0,
            len: 0x60,
            after_calls: 2,
         }]
      );
      assert_eq!(used.dispatches, [0x60]);
   }

   #[test]
   fn debug_fields_follow_sysv_argument_registers() {
      // The head of `<StyleRefinement as Debug>::fmt` in the Linux build: the
      // name in `rsi`, its length in `edx`, the field in `rcx` and the vtable
      // in `r8`.
      let code = [
         0x55, 0x53, 0x48, 0x83, 0xEC, 0x18, 0x48, 0x89, 0xFB, 0x48, 0x8D, 0x15, 0x84, 0x1C, 0x56,
         0xF0, 0x48, 0x8D, 0x7C, 0x24, 0x08, 0xB9, 0x0F, 0x00, 0x00, 0x00, 0xFF, 0x15, 0xA8, 0x02,
         0x95, 0x04, 0x80, 0xBB, 0x77, 0x02, 0x00, 0x00, 0xFF, 0x40, 0x0F, 0x95, 0xC5, 0x74, 0x25,
         0x48, 0x8D, 0x8B, 0x77, 0x02, 0x00, 0x00, 0x48, 0x8D, 0x35, 0x8D, 0x0C, 0x3F, 0xEF, 0x4C,
         0x8D, 0x05, 0x06, 0x51, 0x5C, 0x04, 0x48, 0x8D, 0x7C, 0x24, 0x08, 0xBA, 0x07, 0x00, 0x00,
         0x00, 0xFF, 0x15, 0x6E, 0xAD, 0x9E, 0x04,
      ];
      assert_eq!(
         debug_fields(Abi::SysV, &code, 0x1546_E250),
         [DebugField {
            name: 0x485_EF18,
            name_len: 7,
            offset: 0x277,
            vtable: Some(0x19A3_3398),
         }]
      );
      assert_eq!(debug_fields(Abi::Win64, &code, 0x1546_E250), []);
   }

   #[test]
   fn arg_use_tracks_value_through_sub_lea_and_cmov_dispatch() {
      // Body-tag jump-table clamp in 2.0.100825 `ReqwestTransport::send`:
      // `sub` + `cmovae` + `lea` must keep `Holds::Value(0x78)` intact through
      // `movsxd`.
      let code = [
         0x48, 0x8B, 0x47, 0x78,             // mov rax, [rdi+0x78]
         0x48, 0x83, 0xE8, 0x02,             // sub rax, 2
         0x6A, 0x03,                         // push 3
         0x59,                               // pop rcx
         0x48, 0x0F, 0x43, 0xC8,             // cmovae rcx, rax
         0x48, 0x8D, 0x51, 0x01,             // lea rdx, [rcx+1]
         0x49, 0x0F, 0x47, 0xD0,             // cmova rdx, r8
         0x48, 0x63, 0x0C, 0x96,             // movsxd rcx, [rsi+rdx*4]
      ];
      let used = arg_use(Abi::SysV, 0, &code, 0x1000);
      assert_eq!(used.dispatches, [0x78]);
   }

   #[test]
   fn arg_use_restores_forward_jmp_constants_across_overwritten_path() {
      // `SendFuture::poll` sets the `Err` tag before jumping over an `Ok` path
      // that clobbers the register linearly before converging at `mov [r14], r13`.
      let code = [
         0x49, 0x89, 0xFE,       // 0x1000: mov r14, rdi
         0x6A, 0x02,             // 0x1003: push 2
         0x41, 0x5D,             // 0x1005: pop r13
         0xEB, 0x03,             // 0x1007: jmp 0x100C
         0x4D, 0x8B, 0x2F,       // 0x1009: mov r13, [r15]
         0x4D, 0x89, 0x2E,       // 0x100C: mov [r14], r13
      ];
      assert_eq!(
         arg_use(Abi::SysV, 0, &code, 0x1000).stores,
         [Store {
            offset:   0,
            size:     8,
            constant: Some(2),
         }]
      );
   }
}
