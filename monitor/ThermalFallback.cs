using System.Diagnostics;
using System.Management;
using System.Runtime.InteropServices;
using LibreHardwareMonitor.Hardware.Motherboard.Lpc.EC;
using LibreHardwareMonitor.PawnIo;
using Microsoft.Win32;

namespace NexBoxMonitor;

/// <summary>
/// LibreHardwareMonitor 对部分笔记本模具（尤其机械革命/同方）没有主板/EC 定义，
/// 在其没有返回可信 CPU/GPU 温度时补充额外数据源；全部失败则保持缺失，不伪造数值。
/// </summary>
internal static class TemperatureFallback
{
    private const double MinPlausibleTempC = 5.0;
    private const double MaxPlausibleTempC = 125.0;

    private static readonly string[] CpuTempNames =
    {
        "Core (Tctl/Tdie)",
        "CPU Package",
        "Tctl",
        "Core",
        "CPU",
        "CPU Core",
        "CPU Temperature",
        "EC CPU Temperature",
        "AMD PMLog CPU Temperature",
        "Thermal Zone Temperature"
    };

    private static readonly string[] GpuTempNames =
    {
        "GPU Core",
        "GPU",
        "Core",
        "GPU Temperature",
        "EC GPU Temperature",
        "AMD PMLog GPU Temperature"
    };

    private static readonly string[] BoardTempNames =
    {
        "System",
        "Motherboard",
        "Board",
        "AUX"
    };

    public static bool IsPlausibleTemperature(double value)
    {
        return !double.IsNaN(value)
            && !double.IsInfinity(value)
            && value >= MinPlausibleTempC
            && value <= MaxPlausibleTempC;
    }

    public static void AppendSensors(List<SensorReading> sensors)
    {
        bool hasCpuTemperature = HasUsableCpuTemperature(sensors);
        bool hasBoardTemperature = HasUsableBoardTemperature(sensors);
        GpuGroup? primaryGpu = FindPrimaryGpuWithoutTemperature(sensors);
        GpuGroup? amdGpu = FindAmdGpuWithoutTemperature(sensors);

        if (!hasCpuTemperature || primaryGpu != null)
        {
            if (MechrevoTemperatureReader.IsMechrevoFamily())
            {
                MechrevoTemperatureReader.Read(out double? ecCpu, out double? ecGpu);
                if (!hasCpuTemperature && ecCpu.HasValue && IsPlausibleTemperature(ecCpu.Value))
                {
                    sensors.Add(CreateSensor("MECHREVO EC", "Motherboard", "EC CPU Temperature", ecCpu.Value));
                    hasCpuTemperature = true;
                }

                if (primaryGpu != null && ecGpu.HasValue && IsPlausibleTemperature(ecGpu.Value))
                {
                    sensors.Add(CreateSensor(primaryGpu.Value.Hardware, primaryGpu.Value.HardwareType, "EC GPU Temperature", ecGpu.Value));
                }
            }
        }

        amdGpu = FindAmdGpuWithoutTemperature(sensors);
        if (!hasCpuTemperature || amdGpu != null)
        {
            AmdAdlTemperatureReader.Read(out double? adlCpu, out double? adlGpu);
            if (!hasCpuTemperature && adlCpu.HasValue && IsPlausibleTemperature(adlCpu.Value))
            {
                sensors.Add(CreateSensor("AMD PMLog", "Cpu", "AMD PMLog CPU Temperature", adlCpu.Value));
                hasCpuTemperature = true;
            }

            if (amdGpu != null && adlGpu.HasValue && IsPlausibleTemperature(adlGpu.Value))
            {
                sensors.Add(CreateSensor(amdGpu.Value.Hardware, amdGpu.Value.HardwareType, "AMD PMLog GPU Temperature", adlGpu.Value));
            }
        }

        if (!hasCpuTemperature || !hasBoardTemperature)
        {
            double? zoneTemperature = AcpiThermalZoneReader.ReadCelsius();
            if (zoneTemperature.HasValue && IsPlausibleTemperature(zoneTemperature.Value))
            {
                sensors.Add(CreateSensor("ACPI Thermal Zone", "Motherboard", "Thermal Zone Temperature", zoneTemperature.Value));
            }
        }
    }

    private static SensorReading CreateSensor(string hardware, string hardwareType, string name, double value)
    {
        return new SensorReading
        {
            Hardware = hardware,
            HardwareType = hardwareType,
            SubHardware = null,
            Name = name,
            SensorType = "Temperature",
            Value = (float)value,
            Unit = "°C"
        };
    }

    private static bool HasUsableCpuTemperature(List<SensorReading> sensors)
    {
        foreach (SensorReading sensor in sensors)
        {
            if (!IsPlausibleTemperature(sensor.Value) || sensor.SensorType != "Temperature")
                continue;

            bool cpuHardware = string.Equals(sensor.HardwareType, "Cpu", StringComparison.OrdinalIgnoreCase)
                || string.Equals(sensor.HardwareType, "SuperIO", StringComparison.OrdinalIgnoreCase)
                || string.Equals(sensor.HardwareType, "Motherboard", StringComparison.OrdinalIgnoreCase);
            if (cpuHardware && ContainsAny(sensor.Name, CpuTempNames))
                return true;
        }

        return false;
    }

    private static bool HasUsableBoardTemperature(List<SensorReading> sensors)
    {
        foreach (SensorReading sensor in sensors)
        {
            if (!IsPlausibleTemperature(sensor.Value) || sensor.SensorType != "Temperature")
                continue;

            bool boardHardware = string.Equals(sensor.HardwareType, "SuperIO", StringComparison.OrdinalIgnoreCase)
                || string.Equals(sensor.HardwareType, "Motherboard", StringComparison.OrdinalIgnoreCase);
            if (boardHardware && ContainsAny(sensor.Name, BoardTempNames))
                return true;

            if (string.Equals(sensor.HardwareType, "SuperIO", StringComparison.OrdinalIgnoreCase)
                && string.Equals(sensor.Name, "Temperature #1", StringComparison.OrdinalIgnoreCase))
            {
                return true;
            }
        }

        return false;
    }

    private static bool HasUsableGpuTemperature(List<SensorReading> sensors, GpuGroup group)
    {
        foreach (SensorReading sensor in sensors)
        {
            if (IsPlausibleTemperature(sensor.Value)
                && sensor.SensorType == "Temperature"
                && sensor.Hardware == group.Hardware
                && sensor.HardwareType == group.HardwareType
                && ContainsExactName(sensor.Name, GpuTempNames))
            {
                return true;
            }
        }

        return false;
    }

    private static List<GpuGroup> GetGpuGroups(List<SensorReading> sensors)
    {
        List<GpuGroup> groups = new();
        foreach (SensorReading sensor in sensors)
        {
            if (!sensor.HardwareType.StartsWith("Gpu", StringComparison.OrdinalIgnoreCase))
                continue;

            GpuGroup candidate = new(sensor.Hardware, sensor.HardwareType);
            if (!groups.Contains(candidate))
                groups.Add(candidate);
        }

        return groups;
    }

    private static GpuGroup? FindPrimaryGpuWithoutTemperature(List<SensorReading> sensors)
    {
        List<GpuGroup> groups = GetGpuGroups(sensors);
        bool hasNvidia = false;
        foreach (GpuGroup group in groups)
        {
            if (group.IsNvidia)
            {
                hasNvidia = true;
                if (!HasUsableGpuTemperature(sensors, group))
                    return group;
            }
        }

        if (hasNvidia)
            return null;

        GpuGroup? firstOther = null;
        foreach (GpuGroup group in groups)
        {
            if (HasUsableGpuTemperature(sensors, group))
                continue;

            if (!group.IsIntel)
                return group;
            if (firstOther == null)
                firstOther = group;
        }

        return firstOther;
    }

    private static GpuGroup? FindAmdGpuWithoutTemperature(List<SensorReading> sensors)
    {
        foreach (GpuGroup group in GetGpuGroups(sensors))
        {
            if (group.IsAmd && !HasUsableGpuTemperature(sensors, group))
                return group;
        }

        return null;
    }

    private static bool ContainsExactName(string value, string[] candidates)
    {
        foreach (string candidate in candidates)
        {
            if (string.Equals(value, candidate, StringComparison.OrdinalIgnoreCase))
                return true;
        }

        return false;
    }

    private static bool ContainsAny(string value, string[] candidates)
    {
        foreach (string candidate in candidates)
        {
            if (value.IndexOf(candidate, StringComparison.OrdinalIgnoreCase) >= 0)
                return true;
        }

        return false;
    }

    private readonly struct GpuGroup : IEquatable<GpuGroup>
    {
        public GpuGroup(string hardware, string hardwareType)
        {
            Hardware = hardware;
            HardwareType = hardwareType;
        }

        public string Hardware { get; }
        public string HardwareType { get; }
        public bool IsNvidia => string.Equals(HardwareType, "GpuNvidia", StringComparison.OrdinalIgnoreCase);
        public bool IsAmd => string.Equals(HardwareType, "GpuAmd", StringComparison.OrdinalIgnoreCase);
        public bool IsIntel => string.Equals(HardwareType, "GpuIntel", StringComparison.OrdinalIgnoreCase);

        public bool Equals(GpuGroup other)
        {
            return Hardware == other.Hardware && HardwareType == other.HardwareType;
        }

        public override bool Equals(object? obj)
        {
            return obj is GpuGroup other && Equals(other);
        }

        public override int GetHashCode()
        {
            unchecked
            {
                return (StringComparer.Ordinal.GetHashCode(Hardware) * 397)
                    ^ StringComparer.Ordinal.GetHashCode(HardwareType);
            }
        }
    }
}

internal static class MechrevoTemperatureReader
{
    private const uint IoctlEcRead = 0x9C40A488u;
    private const uint GenericReadWrite = 0xC0000000u;
    private const uint FileShareReadWrite = 3u;
    private const uint OpenExisting = 3u;
    private static readonly IntPtr InvalidHandleValue = new(-1);

    private static readonly string[] VendorKeywords =
    {
        "MECHREVO",
        "TONGFANG",
        "UNIWILL",
        "MACHEK",
        "THUNDEROBOT",
        "BITLAND",
        "BAOLONGDA",
        "BAO LONG DA"
    };

    private static bool? _isMechrevoFamily;
    private static DateTime _nextAttemptUtc = DateTime.MinValue;
    private static DateTime _nextAcpiDriverAttemptUtc = DateTime.MinValue;
    private static double? _cachedCpu;
    private static double? _cachedGpu;
    private static bool _loggedUnavailable;
    private static bool _loggedSuccess;
    private static bool _loggedPawnIoError;

    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    private static extern IntPtr CreateFileW(
        string fileName,
        uint desiredAccess,
        uint shareMode,
        IntPtr securityAttributes,
        uint creationDisposition,
        uint flagsAndAttributes,
        IntPtr templateFile);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool DeviceIoControl(
        IntPtr device,
        uint ioControlCode,
        byte[] inputBuffer,
        uint inputSize,
        byte[] outputBuffer,
        uint outputSize,
        out uint bytesReturned,
        IntPtr overlapped);

    [DllImport("kernel32.dll")]
    private static extern bool CloseHandle(IntPtr handle);

    public static bool IsMechrevoFamily()
    {
        if (_isMechrevoFamily.HasValue)
            return _isMechrevoFamily.Value;

        bool detected = false;
        try
        {
            using RegistryKey? bios = Registry.LocalMachine.OpenSubKey(@"HARDWARE\DESCRIPTION\System\BIOS");
            if (bios != null)
            {
                string[] names =
                {
                    "SystemManufacturer",
                    "SystemProductName",
                    "BaseBoardManufacturer",
                    "BaseBoardProduct"
                };
                foreach (string name in names)
                {
                    string value = bios.GetValue(name) as string ?? string.Empty;
                    if (ContainsVendorKeyword(value))
                    {
                        detected = true;
                        break;
                    }
                }
            }
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[NexBoxMonitor] 读取主板厂商信息失败: {ex.GetType().Name}: {ex.Message}");
        }

        _isMechrevoFamily = detected;
        if (!detected && !_loggedUnavailable)
        {
            _loggedUnavailable = true;
            Console.Error.WriteLine("[NexBoxMonitor] 未识别为机械革命/同方模具，跳过机械革命 EC 温度读取");
        }

        return detected;
    }

    public static void Read(out double? cpu, out double? gpu)
    {
        if (DateTime.UtcNow < _nextAttemptUtc)
        {
            cpu = _cachedCpu;
            gpu = _cachedGpu;
            return;
        }

        cpu = null;
        gpu = null;

        bool pawnIoInstalled = false;
        try
        {
            pawnIoInstalled = PawnIo.IsInstalled;
        }
        catch
        {
            pawnIoInstalled = false;
        }

        if (pawnIoInstalled)
            ReadViaPawnIo(out cpu, out gpu);

        if (!cpu.HasValue && !gpu.HasValue && DateTime.UtcNow >= _nextAcpiDriverAttemptUtc)
            ReadViaAcpiDriver(out cpu, out gpu);

        bool available = cpu.HasValue || gpu.HasValue;
        _cachedCpu = cpu;
        _cachedGpu = gpu;
        _nextAttemptUtc = DateTime.UtcNow.AddSeconds(available ? 1 : 5);
        if (available && !_loggedSuccess)
        {
            _loggedSuccess = true;
            Console.Error.WriteLine(
                $"[NexBoxMonitor] 机械革命 EC 温度可用: CPU={cpu?.ToString("0.#") ?? "--"}°C, GPU={gpu?.ToString("0.#") ?? "--"}°C");
        }
    }

    private static void ReadViaPawnIo(out double? cpu, out double? gpu)
    {
        cpu = null;
        gpu = null;
        try
        {
            ushort[] registers = { 0x043E, 0x044F };
            byte[] values = new byte[registers.Length];
            using (WindowsEmbeddedControllerIO io = new())
            {
                io.Read(registers, values);
            }

            if (TemperatureFallback.IsPlausibleTemperature(values[0]))
                cpu = values[0];
            if (TemperatureFallback.IsPlausibleTemperature(values[1]))
                gpu = values[1];
        }
        catch (Exception ex)
        {
            if (!_loggedPawnIoError)
            {
                _loggedPawnIoError = true;
                Console.Error.WriteLine($"[NexBoxMonitor] 机械革命 EC 温度读取失败（PawnIO）: {ex.GetType().Name}: {ex.Message}");
            }
        }
    }

    private static void ReadViaAcpiDriver(out double? cpu, out double? gpu)
    {
        cpu = null;
        gpu = null;
        IntPtr handle = IntPtr.Zero;
        try
        {
            handle = CreateFileW(
                @"\\.\ACPIDriver",
                GenericReadWrite,
                FileShareReadWrite,
                IntPtr.Zero,
                OpenExisting,
                0,
                IntPtr.Zero);
            if (handle == IntPtr.Zero || handle == InvalidHandleValue)
            {
                _nextAcpiDriverAttemptUtc = DateTime.UtcNow.AddSeconds(60);
                return;
            }

            if (TryReadDriverByte(handle, 0x043E, out byte rawCpu)
                && TemperatureFallback.IsPlausibleTemperature(rawCpu))
                cpu = rawCpu;
            if (TryReadDriverByte(handle, 0x044F, out byte rawGpu)
                && TemperatureFallback.IsPlausibleTemperature(rawGpu))
                gpu = rawGpu;

            if (!cpu.HasValue && !gpu.HasValue)
                _nextAcpiDriverAttemptUtc = DateTime.UtcNow.AddSeconds(60);
        }
        catch
        {
            _nextAcpiDriverAttemptUtc = DateTime.UtcNow.AddSeconds(60);
        }
        finally
        {
            if (handle != IntPtr.Zero && handle != InvalidHandleValue)
                CloseHandle(handle);
        }
    }

    private static bool TryReadDriverByte(IntPtr handle, ushort address, out byte value)
    {
        byte[] input = BitConverter.GetBytes((uint)address);
        byte[] output = new byte[4];
        bool ok = DeviceIoControl(
            handle,
            IoctlEcRead,
            input,
            (uint)input.Length,
            output,
            (uint)output.Length,
            out _,
            IntPtr.Zero);
        value = ok ? output[0] : (byte)0;
        return ok;
    }

    private static bool ContainsVendorKeyword(string value)
    {
        foreach (string keyword in VendorKeywords)
        {
            if (value.IndexOf(keyword, StringComparison.OrdinalIgnoreCase) >= 0)
                return true;
        }

        return false;
    }
}

internal static class AmdAdlTemperatureReader
{
    private delegate IntPtr AllocCallback(int size);

    [DllImport("atiadlxx.dll")]
    private static extern int ADL2_Main_Control_Create(AllocCallback callback, int enumConnected, out IntPtr context);

    [DllImport("atiadlxx.dll")]
    private static extern int ADL2_Adapter_NumberOfAdapters_Get(IntPtr context, out int count);

    [DllImport("atiadlxx.dll")]
    private static extern int ADL2_New_QueryPMLogData_Get(IntPtr context, int adapterIndex, IntPtr data);

    private const int TempGfxIndex = 28;
    private const int TempCpuIndex = 32;
    private const int SensorCount = 256;
    private const int BufferSize = 4 + SensorCount * 8;

    private static AllocCallback? _callback;
    private static IntPtr _context;
    private static IntPtr _buffer;
    private static readonly byte[] ZeroBuffer = new byte[BufferSize];
    private static bool _initialized;
    private static bool _available;
    private static int _adapterIndex = -1;

    public static void Read(out double? cpu, out double? gpu)
    {
        cpu = null;
        gpu = null;
        Initialize();
        if (!_available || _context == IntPtr.Zero || _buffer == IntPtr.Zero)
            return;

        if (Query(_adapterIndex, out int rawCpu, out int rawGfx))
        {
            if (TemperatureFallback.IsPlausibleTemperature(rawCpu))
                cpu = rawCpu;
            if (TemperatureFallback.IsPlausibleTemperature(rawGfx))
                gpu = rawGfx;
        }
    }

    private static void Initialize()
    {
        if (_initialized)
            return;
        _initialized = true;

        try
        {
            _callback = Allocate;
            int status = ADL2_Main_Control_Create(_callback, 1, out _context);
            if (status != 0 || _context == IntPtr.Zero)
                return;

            status = ADL2_Adapter_NumberOfAdapters_Get(_context, out int count);
            if (status != 0 || count <= 0)
                return;

            _buffer = Marshal.AllocHGlobal(BufferSize);
            int adapterLimit = count < 32 ? count : 32;
            for (int adapter = 0; adapter < adapterLimit; adapter++)
            {
                if (!Query(adapter, out int rawCpu, out int rawGfx))
                    continue;

                if (TemperatureFallback.IsPlausibleTemperature(rawCpu)
                    || TemperatureFallback.IsPlausibleTemperature(rawGfx))
                {
                    _adapterIndex = adapter;
                    _available = true;
                    Console.Error.WriteLine(
                        $"[NexBoxMonitor] AMD PMLog 温度可用: 适配器 {adapter}/{count}, CPU={rawCpu}°C, iGPU={rawGfx}°C");
                    break;
                }
            }
        }
        catch (DllNotFoundException)
        {
            _available = false;
        }
        catch (BadImageFormatException)
        {
            _available = false;
        }
        catch (EntryPointNotFoundException)
        {
            _available = false;
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[NexBoxMonitor] AMD PMLog 初始化失败: {ex.GetType().Name}: {ex.Message}");
        }
    }

    private static bool Query(int adapter, out int cpu, out int gpu)
    {
        cpu = -1;
        gpu = -1;
        if (_context == IntPtr.Zero || _buffer == IntPtr.Zero)
            return false;

        try
        {
            Marshal.Copy(ZeroBuffer, 0, _buffer, BufferSize);
            if (ADL2_New_QueryPMLogData_Get(_context, adapter, _buffer) != 0)
                return false;

            cpu = Marshal.ReadInt32(_buffer, 4 + TempCpuIndex * 8 + 4);
            gpu = Marshal.ReadInt32(_buffer, 4 + TempGfxIndex * 8 + 4);
            return true;
        }
        catch
        {
            return false;
        }
    }

    private static IntPtr Allocate(int size)
    {
        return Marshal.AllocHGlobal(size);
    }
}

internal static class AcpiThermalZoneReader
{
    private sealed class CounterEntry
    {
        public CounterEntry(PerformanceCounter counter, double divisor)
        {
            Counter = counter;
            Divisor = divisor;
        }

        public PerformanceCounter Counter { get; }
        public double Divisor { get; }
    }

    private static readonly List<CounterEntry> Counters = new();
    private static bool _pdhResolved;
    private static DateTime _nextWmiAttemptUtc = DateTime.MinValue;
    private static DateTime _lastWmiSuccessUtc = DateTime.MinValue;
    private static double? _lastWmiTemperature;
    private static bool _loggedPdh;
    private static bool _loggedWmi;

    public static double? ReadCelsius()
    {
        double? pdh = ReadPdh();
        if (pdh.HasValue)
            return pdh;

        return ReadWmi();
    }

    private static double? ReadPdh()
    {
        EnsurePdh();
        double? best = null;
        foreach (CounterEntry entry in Counters)
        {
            try
            {
                float raw = entry.Counter.NextValue();
                double celsius = raw / entry.Divisor - 273.15;
                if (TemperatureFallback.IsPlausibleTemperature(celsius)
                    && (!best.HasValue || celsius > best.Value))
                {
                    best = celsius;
                }
            }
            catch
            {
                // 单个实例失效不影响其余热区。
            }
        }

        if (best.HasValue && !_loggedPdh)
        {
            _loggedPdh = true;
            Console.Error.WriteLine($"[NexBoxMonitor] ACPI 热区温度可用（PDH）: {best.Value:0.0}°C");
        }

        return best;
    }

    private static void EnsurePdh()
    {
        if (_pdhResolved)
            return;
        _pdhResolved = true;

        try
        {
            PerformanceCounterCategory category = new("Thermal Zone Information");
            string[] instances = category.GetInstanceNames();
            int limit = instances.Length < 8 ? instances.Length : 8;
            for (int i = 0; i < limit; i++)
            {
                try
                {
                    Counters.Add(new CounterEntry(
                        new PerformanceCounter("Thermal Zone Information", "High Precision Temperature", instances[i], true),
                        10.0));
                    continue;
                }
                catch
                {
                }

                try
                {
                    Counters.Add(new CounterEntry(
                        new PerformanceCounter("Thermal Zone Information", "Temperature", instances[i], true),
                        1.0));
                }
                catch
                {
                }
            }
        }
        catch (InvalidOperationException)
        {
        }
        catch (Exception ex)
        {
            Console.Error.WriteLine($"[NexBoxMonitor] ACPI 热区 PDH 初始化失败: {ex.GetType().Name}: {ex.Message}");
        }
    }

    private static double? ReadWmi()
    {
        DateTime now = DateTime.UtcNow;
        if (_lastWmiTemperature.HasValue && (now - _lastWmiSuccessUtc).TotalSeconds < 1.0)
            return _lastWmiTemperature;
        if (now < _nextWmiAttemptUtc)
            return null;

        _nextWmiAttemptUtc = now.AddMinutes(5);
        try
        {
            EnumerationOptions options = new()
            {
                Timeout = TimeSpan.FromMilliseconds(800),
                ReturnImmediately = true
            };
            using ManagementObjectSearcher searcher = new(
                new ManagementScope(@"\\.\root\WMI"),
                new ObjectQuery("SELECT CurrentTemperature FROM MSAcpi_ThermalZoneTemperature"),
                options);

            double? best = null;
            foreach (ManagementObject item in searcher.Get())
            {
                if (item["CurrentTemperature"] == null)
                    continue;
                double decikelvin = Convert.ToDouble(item["CurrentTemperature"]);
                double celsius = decikelvin / 10.0 - 273.15;
                if (TemperatureFallback.IsPlausibleTemperature(celsius)
                    && (!best.HasValue || celsius > best.Value))
                {
                    best = celsius;
                }
            }

            if (best.HasValue)
            {
                _lastWmiTemperature = best;
                _lastWmiSuccessUtc = now;
                _nextWmiAttemptUtc = now.AddSeconds(1);
                if (!_loggedWmi)
                {
                    _loggedWmi = true;
                    Console.Error.WriteLine($"[NexBoxMonitor] ACPI 热区温度可用（WMI）: {best.Value:0.0}°C");
                }
            }

            return best;
        }
        catch
        {
            return null;
        }
    }
}
