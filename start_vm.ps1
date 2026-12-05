$vmxPath = "H:\LinuxOSbykrlmrk\MAI\VMs\marklinux-uefi-test\marklinux-uefi-test.vmx"
$vmrun = "C:\Program Files\VMware\VMware Workstation\vmrun.exe"

Write-Host "Starting VMware VM..."
Write-Host "VMX: $vmxPath"

$proc = Start-Process -FilePath $vmrun -ArgumentList @("start", $vmxPath, "nogui") -PassThru -NoNewWindow
Write-Host "VM start command completed. Process ID: $($proc.Id)"

# Wait for VM to boot
Start-Sleep -Seconds 30

# Check if VM is running
$listOutput = & $vmrun list
Write-Host "=== VMware VM List ==="
Write-Host $listOutput
