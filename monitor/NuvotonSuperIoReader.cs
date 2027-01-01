using System.Reflection;

namespace NexBoxMonitor;

/// <summary>
/// NCT6793D SuperIO 主板温度直读（绕过 LHM 0.9.6 的温度源寄存器映射问题）。
/// 通过 LHM 已加载的 PawnIO LpcIo 模块访问 SuperIO 配置端口，直接读取 SYSTIN 寄存器 (0x77/0x78) 与备用寄存器 (0x490)。
/// </summary>
internal static class NuvotonSuperIoReader
{
    private static bool _probed;
    private static bool _supported;
    private static object? _lpc;
    private static MethodInfo? _selectSlot;
    private static MethodInfo? _readPort;
    private static MethodInfo? _writePort;
    private static MethodInfo? _readReg;
    private static MethodInfo? _writeReg;
    private static MethodInfo? _readWord;
    private static ushort _regPort;
    private static ushort _valPort;
    private static ushort _hwmAddr;
    private static double _lastValue;
    private static DateTime _lastReadUtc = DateTime.MinValue;

    public static bool TryReadBoardTemp(out double value)
    {
        value = 0;
        try
        {
            if (!_probed)
                Probe();

            if (!_supported)
                return false;

            // 轮询间隔很短时复用 1 秒内结果，避免每次都做端口访问
            double v;
            if ((DateTime.UtcNow - _lastReadUtc).TotalMilliseconds < 900)
            {
                v = _lastValue;
            }
            else
            {
                v = ReadSystemTemp();
                _lastReadUtc = DateTime.UtcNow;
                _lastValue = v;
            }

            if (!IsPlausible(v))
                return false;

            value = v;
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static bool IsPlausible(double v)
    {
        return !double.IsNaN(v) && !double.IsInfinity(v) && v >= 5.0 && v <= 125.0;
    }

    private static void Probe()
    {
        _probed = true;
        try
        {
            Assembly asm = typeof(LibreHardwareMonitor.Hardware.Computer).Assembly;
            Type? lpcType = asm.GetType("LibreHardwareMonitor.PawnIo.LpcIo");
            if (lpcType == null)
                return;
            _lpc = Activator.CreateInstance(lpcType, true);
            if (_lpc == null)
                return;
            const BindingFlags flags = BindingFlags.Public | BindingFlags.NonPublic | BindingFlags.Instance;
            _selectSlot = lpcType.GetMethod("SelectSlot", flags);
            _readPort = lpcType.GetMethod("ReadPort", flags);
            _writePort = lpcType.GetMethod("WritePort", flags);
            _readReg = lpcType.GetMethod("ReadByte", flags);
            _writeReg = lpcType.GetMethod("WriteByte", flags);
            _readWord = lpcType.GetMethod("ReadWord", flags);
            if (_selectSlot == null || _readPort == null || _writePort == null || _readReg == null || _writeReg == null)
                return;

            int[] slots = { 0, 1 };
            ushort[] regPorts = { 0x2E, 0x4E };
            ushort[] valPorts = { 0x2F, 0x4F };
            for (int i = 0; i < slots.Length; i++)
            {
                if (TryProbePort(slots[i], regPorts[i], valPorts[i]))
                {
                    _supported = true;
                    return;
                }
            }
        }
        catch
        {
            _supported = false;
        }
    }

    private static bool TryProbePort(int slot, ushort regPort, ushort valPort)
    {
        try
        {
            _selectSlot!.Invoke(_lpc, new object[] { slot });
            WritePort(regPort, 0x87);
            WritePort(regPort, 0x87);
            byte chipId = ReadReg(0x20);
            byte revision = ReadReg(0x21);
            if (chipId != 0xD1)
            {
                WritePort(regPort, 0xAA);
                return false;
            }

            // 选择 Hardware Monitor 逻辑设备 0x0B
            WriteReg(0x07, 0x0B);
            ushort addr = _readWord != null
                ? Convert.ToUInt16(_readWord.Invoke(_lpc, new object[] { (byte)0x60 }))
                : (ushort)(ReadReg(0x60) | (ReadReg(0x61) << 8));
            if (addr < 0x100 || (addr & 0xF007) != 0)
            {
                WritePort(regPort, 0xAA);
                return false;
            }

            // 解除 NCT679x 硬件监控 I/O 空间锁
            byte lockOpt = ReadReg(0x28);
            if ((lockOpt & 0x10) != 0)
                WriteReg(0x28, (byte)(lockOpt & ~0x10));
            WritePort(regPort, 0xAA);

            _regPort = regPort;
            _valPort = valPort;
            _hwmAddr = addr;
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static void WritePort(ushort port, byte value)
    {
        _writePort!.Invoke(_lpc, new object[] { port, value });
    }

    private static byte ReadPort(ushort port)
    {
        return (byte)_readPort!.Invoke(_lpc, new object[] { port })!;
    }

    private static byte ReadReg(byte register)
    {
        return (byte)_readReg!.Invoke(_lpc, new object[] { register })!;
    }

    private static void WriteReg(byte register, byte value)
    {
        _writeReg!.Invoke(_lpc, new object[] { register, value });
    }

    private static void SelectBank(byte bank)
    {
        WritePort((ushort)(_hwmAddr + 5), 0x4E);
        WritePort((ushort)(_hwmAddr + 6), bank);
    }

    private static byte ReadBankReg(byte bank, byte reg)
    {
        SelectBank(bank);
        WritePort((ushort)(_hwmAddr + 5), reg);
        return ReadPort((ushort)(_hwmAddr + 6));
    }

    private static double ReadSystemTemp()
    {
        // SYSTIN: bank 0 寄存器 0x77 (整数 part，sbyte<<1) + 0x78 bit7 (0.5 精度)；备用寄存器 0x490 整数度。
        byte integer = ReadBankReg(0, 0x77);
        byte half = ReadBankReg(0, 0x78);
        int raw = ((sbyte)integer << 1) | ((half >> 7) & 0x1);
        double primary = 0.5 * raw;

        byte altByte = ReadBankReg(4, 0x90);
        double alt = (sbyte)altByte;

        return IsPlausible(primary) ? primary : alt;
    }

}
